# M20 — Giao diện mới & chỉn chu toàn app (New look and whole-app polish) Implementation Plan

This milestone applies the approved identity B "Terminal" to every screen. Its sources:
- B3 (Chat and Terminal) and B4 (Split view and the light theme), both approved 26/11/2026.
- The six layout fixes of review B5.
- The Settings reorganisation and the per-pane fixes of review C1.
- One glossary for every Vietnamese string.
- The Database screen.

The app keeps every feature. What changes is how each screen looks, where each control sits and what each thing is called.

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development or superpowers:executing-plans.
> Steps use checkbox (`- [ ]`) syntax.

**Goal:** S-VI-1..14 (SPEC §26, added by T00).
- Plan written 26/11/2026. The user approved the demo and answered both decisions on 26/11/2026.
- Position (user orders 27/11/2026: "làm xong chống đơ -> cập nhật giao diện mới rồi release app trước 1 bản",
  "tranh thủ nhất có thể"):
  - M21 (Chống đơ), then this milestone, then M22, the first release (`docs/plans/M22-first-release.md`). M18 and the rest wait until after M22.
  - Two Codex lanes run it (user approved 27/11/2026). Lane B starts at T01 while M21 still runs; M21's lane U
    becomes lane A after M21-T08b. See **Lanes and file owners**.
  - The displayed name becomes **Termplex** in T01b (user 27/11/2026). The identifier `com.agentconsole.app`, and
    so the data folder, stays.
- Sources, outside the repo, in `Desktop/agent-console-files/giao-dien-toi/`:
  - mocks `B3-*.png` and `B4-*.png`;
  - layout notes `B5-gop-y-*.png`;
  - the after-plan demo `D1-*.png` … `D8-*.png` (B5 points applied, Settings, Database), approved 26/11/2026;
  - review `C1-danh-gia-cai-dat-va-toan-app.md`.

**Decisions (answered by the user on 26/11/2026):**
1. **Mono font: bundle JetBrains Mono**, as the mocks do.
   - Format: variable woff2, latin + latin-ext + vietnamese subsets, SIL OFL, packaged the way Geist is.
   - Not chosen: the system stack `"Cascadia Mono", Consolas` with no new file (the look would vary by machine).
2. **Position: right after M17**, before M15-T03 and M18. Not chosen: after M15. Superseded on 27/11/2026 by the
   order under **Goal**: M15 was dropped on 26/11/2026 and M17 is closed.

**Done criteria:**
- **Mocks matched.** Every screen in `docs/design/identity/` matches its mock at 1440×900:
  - in dark and light, in vi and en;
  - checked by the CEO side by side, with a NOTE per task.
- **Contrast.** S-GL-9 holds for every token pair on every surface it is drawn on:
  - in both themes, with and without a background image;
  - covered by the `ui/src/a11y.test.tsx` PAIRS (extended by T02).
- **No raw colour.**
  - In CSS: no colour outside `tokens.css`. `ui/src/styles/scale.test.ts` already enforces this.
  - In TS, colours are allowed only in:
    - the terminal palette (`features/terminal/theme.ts`);
    - the project palette (`features/sidebar/colors.ts`);
    - the fakes (`ipc/seed.ts`, `ipc/preview.ts`).
- **Words.** The glossary guard and the notice-key guard pass (T01). The reference app's name appears nowhere in the UI (existing
  test), and "Agent Console" nowhere a user sees it (T01b).
- **No new dependency.** No crate, npm package, Tauri plugin or capability is added, and ARCHITECTURE §1 is unchanged. The only new files are the mono font (decision 1).
- **No setting lost.** Moved settings rows keep their stored block and key, so no stored value is lost (T14 test). No migration is needed.
  - T23 upgrades two untouched terminal defaults once, by `defaults_version` (S-VI-18). It is not a DB migration.
  - T23 removes the dead `attention_highlight` row; its stored value stays.
- **Layout budgets (S-VI-9).**
  - Measured by the CEO at 1440×900, 1280×720 and 960×600.
  - Recorded in each task's NOTE.
- **Checks.** `npm run check` is green. `node scripts/traceability.mjs --check` passes with S-VI-1..18 and S-TM-6 covered.

**Architecture:** ARCHITECTURE §22 (added by T00).
- **Tokens:**
  - one set in `ui/src/styles/tokens.css` (Appendix A), semantic names only;
  - the legacy names banned in `tokens.test.ts` stay banned.
- **New UI pieces:**
  - `ui/src/ui/StateGlyph.tsx` (T04);
  - `ui/src/ui/PromptLine.tsx` (T08, reused by T10 and T13);
  - `ui/src/features/chat/TurnReceipt.tsx` (T07);
  - `ui/src/features/details/overlay.ts` (T05);
  - `ui/src/features/terminal/links.ts` (T11);
  - `ui/src/features/chat/TaskGroup.tsx` (T22);
  - `ui/src/features/fonts/FontPicker.tsx` and `fontStack.ts` (T23).
- **Model:**
  - `features/chat/group.ts` gains `ReceiptBlock` (T07).
  - `SidebarPrefs` (`model.rs:765`) gains `hosts_collapsed` (T06).
  - `CleanupSettings` (`settings_blocks/cleanup.rs:18`) gains `enabled: Option<bool>` (T18).
  - Both use serde defaults and need no migration.
  - `TaskProgress`, `TaskFinished` and `TaskStep` gain optional fields, with serde defaults and no migration (T22).
  - `TerminalSettings` gains `defaults_version` (T23; serde default 0, upgraded once on read).
  - `Session` gains `state_guessed` (T24; never stored).
- **IPC:** two new commands, `open_in_editor_at` (T11; this computer and remote hosts) and `fonts_installed` (T23).
  No new event; T22 adds optional fields to three task events.
- **Settings:** `SETTINGS_GROUPS` becomes `["start", "app", "agents", "git", "machines", "about", "repositories"]` (T14).

**Tech stack:**
- UI: React 19 + TS, CSS custom properties, Vitest + jsdom.
- Terminal links: the xterm link provider. xterm is already a dependency.
- Rust: `open.rs` (T11), two serde fields, `fonts.rs` plus the GDI font list in `src-tauri` (T23), and
  `sessions/terminal.rs` (T24).
- Screenshots: Edge headless on the fake-data UI (Vite dev server), each lane in its own port range.

**Spec:** SPEC §26 (new, S-VI-1..14; T00 copies it from Appendix D). S-VI-15 added 30/11/2026 (T22).
  S-VI-16 (T10), S-VI-17 and S-VI-18 (T23), and S-TM-6 (T24) added 30/11/2026.
- Amended: S-SH-1, S-SH-2, S-TEAM-4, S-GL-7, S-CH-1, S-CH-2, S-CH-8, S-CH-12, S-SB-2, S-DT-2, S-SV-3, S-ST-2, S-TM-4, S-SE-1.
  On 30/11/2026 also: S-TM-3, S-UB-12, S-UB-13, S-VI-2, S-VI-5, S-VI-7, S-TEAM-13, S-SE-3, S-SE-8.
- S-UX-9 moves from M18-T06 to T05.
- Reused: S-GL-9, S-GL-11, S-GL-13, S-SV-1/2, S-PA (palette), S-OPS dev servers, S-DB-10..17.

**Lanes and file owners** (27/11/2026; replaces "T00 → T21, one at a time"):
- **Foundation**, in this order: T00 (CEO, docs) → T01 → T01b → T02 → T03. Lane B (Codex "M20B") does T01 to T03.
- **Lane A** (title bar, status bar, sidebar, chat, terminal, split view, dialogs): T04, then T05, T06 and T07 in
  any order, then T08 → T09 → T10 → T11 → T12 → T13. M21's lane U (Codex "M21U") takes it after M21-T08b.
  T22 (added 30/11/2026) comes right after T07, before T08.
  - 30/11/2026, the user's WSL priority: lane A goes T09 → T10 → T22 → T11 → T12.
- **Lane C** (Codex "M20C", 30/11/2026): T08 → T13 → T24. T24 goes before T13 if its step 0 is done first.
- **Lane B** (Settings, hosts, Database): T14 → T15 → T16 → T23 → T17 → T18 → T19 (T23 added 30/11/2026, after
  T15's follow-up T15c). T19 also needs lane A's T05 and T09.
- **Join:** T20 after T13 and T19, then T21 (CEO).
- **Taking a task.** A lane takes its next task once the task's **Depends** are merged and no open task, of M20 or
  M21, has a file in common with it. A lane with nothing ready may take the other lane's next ready task, after a
  CLAIM line on the BOARD. M21 goes first: when an M21 task and an M20 task change the same file, the M20 task
  waits or rebases, and it keeps every M21 state, button and test.
- **M21-T10b** (M21's closing soak, by M21U once lane R is done) runs as a quiet window: no M20 gate or heavy job
  during it. Its NOTE names the M20 tasks already on the measured main.

| Shared file | Owner | What other tasks may do |
|---|---|---|
| `ui/src/i18n/vi.ts`, `en.ts` | T01 | After T01, new keys go in the task's own `ui/src/i18n/settings/look<nn>.{vi,en}.ts` (T19: `ui/src/i18n/db/look19.{vi,en}.ts`). |
| Existing fragments (`i18n/settings/*`, `i18n/db/*`) | T01 (wording) | Later tasks add keys in their own fragment; wording found wrong later goes to T21. M21 fragments merged after T01 (`rs0x`, `st08`) follow the glossary, which the guard checks. |
| `tokens.css` | T02 | After T04 only lane B: T19 removes `--status-success-bg` and `--status-success-border`, T20 changes light values and the scrim. Lane A adds no token: the CEO writes a missing one into Appendix A and the next lane B task adds it. |
| `primitives.css`, `menu.css`, `modal.css`, `flash.css`, `viewer.css` | T03 | Frozen after T03. |
| `ui/src/a11y.test.tsx` | T02 | T01b (one line, before T02), T20. |
| `ui/src/app/App.tsx` | T05 | T19 (after T05), T20. M21-T08a's error boundaries stay. |
| `ui/src/state/ui.ts` | T06, T09 | T19 (after T09). |
| `features/terminal/TerminalView.tsx` | T10, T11 | M21-T03, T04a and T04b merge first. T23 changes only the `fontFamily` line of `xtermOptions` and may be open beside T10; the one that merges second merges main first and keeps both. |
| `src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake}.ts` | T11, T23 | T01b (one string in `main.rs`); M21-T04a and T04b merge first. T23 comes first; T11 waits while T23 is open. |
| `crates/ac-core/src/model.rs` and bindings | T06 | M21-T05b merges first; T18 regenerates only `CleanupSettings.ts`, T23 only `TerminalSettings.ts` and `FontInfo.ts`, T24 only `Session.ts`. |
| `crates/ac-core/src/sessions/terminal.rs` | T24 | No other M20 task. |
| `features/palette/*` | T04, then T13 | – |
| `features/sidebar/colors.ts` (project palette) | T18 | Lane A only reads it. |
| `features/terminal/theme.ts` (ANSI palette) | T02 | – |
| `ROADMAP.md`, `TRACEABILITY.md` | Each task ticks its own lines | M21 writes there too; merge.sh merges 3-way. |

**Every UI task also does the following (not repeated below):**
1. **Test first.** Write the listed failing tests and see them go red for the stated reason; record the red run in the task's NOTE.
2. **Screenshots** (the lane takes them with Edge headless; the CEO checks them against the mocks before merge).
   - The task's screens at 1440×900 and 960×600, in dark and light, in vi and en, next to the matching mock in `docs/design/identity/`.
   - Saved in `Desktop/agent-console-files/screenshots/<dd-mm>/M20/T<nn>/`.
   - A tracked file never contains a `C:/Users` path.
3. **Wording.** Check every new or changed vi string against `docs/design/GLOSSARY.md`. The en text must read as natural English, not as a translation.
4. **Benchmark.** The result matches or beats the line under the task (quality bar: the market leaders).
5. **M21 stays.** A restyled component keeps every M21 state, button and test: Thử lại after a deadline, Hiện đầy
   đủ / Thu gọn, the pending message and Gửi lại, the stall notice, the inline error frames, the terminal notices.
6. **Colour (S-VI-1).**
   - No literal colour.
   - Orange only for "needs you".
   - Cyan only for the primary action, links, selection and focus.
   - Red, green and amber only as small state marks, diff lines and danger.

---

### Task M20-T00 (D): Spec, design docs, glossary, reference mocks

**Files:**
- `docs/product/SPEC.md`: §26 = Appendix D, plus the amendments listed under **Spec**.
- `docs/architecture/ARCHITECTURE.md`: new §22.
- `docs/design/DESIGN_SYSTEM.md` and `docs/design/DESIGN.md`.
- `docs/design/GLOSSARY.md` (new) = Appendix B.
- `docs/design/identity/` (new): the approved mock images (7 B mocks, 8 D demos) and a `README.md`.
- `docs/product/TRACEABILITY.md`: accepted gaps "planned in M20-Tnn" for S-VI-1..14.
- `AGENTS.md`: the visual reference becomes `docs/design/identity/`.
- `docs/plans/ROADMAP.md`.
- `docs/plans/M18-work-ux.md`: under T06, the line `> MOVED to M20-T05 (S-UX-9 is built with the status ledger).` and the ROADMAP line for M18-T06 marked the same way.

**Changes to DESIGN_SYSTEM.md:**
- Title: "Design system — agent-console (identity B "Terminal")".
- The values come from Appendix A and the mocks, not from the reference app.
- D1: the accent becomes cyan.
- D2: add the mono font (decision 1).
- **D3 is superseded.** The user's prompt becomes a full-width block marked "›", not a right-aligned bubble (B3, approved 26/11/2026).
- §4: section labels become mono 11px uppercase with letter-spacing .08em and room for Vietnamese marks (S-GL-11). This replaces the old rule "sentence case, uppercase hurts diacritics".
- C10: compare screenshots with `docs/design/identity/`, not with the reference app.

**Changes to DESIGN.md:** one page with the colour rules (S-VI-1), the "›" rule (S-VI-4) and the shape rules (S-VI-2).

**Mock images in the repo:**
- Copy `B3-chat-dang-lam.png`, `B3-chat-can-ban.png`, `B3-terminal.png`, `B4-xem-song-song.png`, `B4-chat-can-ban-sang.png`, `B4-terminal-sang.png` and `B4-xem-song-song-sang.png` from `Desktop/agent-console-files/giao-dien-toi/`.
- Copy the demo `D1-chat-dang-chay.png` … `D8-csdl-chua-mo-bang.png` (approved 26/11/2026) from the same folder. Where a B mock and a D demo differ, the D demo wins: it has the B5 points applied.
- The mock HTML sources stay outside the repo, because they load web fonts and contain local paths.

- [x] Everything above is done. `node scripts/traceability.mjs --check` and `npm run check` are green; the portability test confirms that no `C:/Users` path was added.

---

### Task M20-T01 (U): One glossary for every string; the missing notice keys

> NOTE (27/11, CEO): six notice keys, not four: + notice.sw_mode_mapped and notice.sw_resume_failed (M15, dormant), placeholder-free like the others.

> NOTE (27/11, CEO 16:03): two narrow test adaptations approved. `AgentModes.test.tsx:59` searches the renamed label `permission mode` instead of `starts in`. `StopLeadDialog.test.tsx:56,269` scopes its two global confirmation queries to the open dialog because the required “Dừng cả nhóm” label also names a toolbar button. Every other interaction/state/API/keyboard assertion stays unchanged; no production or keyword changes.

> NOTE (CEO review r0, 27/11 16:07): Database server keeps “máy chủ” in its six existing keys, with explicit glossary-guard exceptions and the contextual row in `docs/design/GLOSSARY.md`. English panel transparency keeps its meaning; RAM threshold keeps GB; SSH empty copy covers zero configured aliases; backup copy quotes “Missing” and preserves the skipped-worktree reason; the app-data error uses natural English. Appendix B is corrected below.

> NOTE (CEO review r1, 27/11 17:26): The Chat pointer uses “Default permission modes” / “Chế độ quyền mặc định” so the generic “permission mode” search reaches the agents' actual fields first. Keep `AgentModes.test.tsx` unchanged; Appendix B is corrected below.

> NOTE (M20B, 28/11): RED: the UI run had 2 assertion failures in 62 tests (218 glossary violations, including 15 old-tone values on the task base, and the raw base-refresh notice); the Rust guard found six missing keys in each language. Exact GREEN: UI 62/62, Rust source guards 6/6; the later permission-search correction passed 42/42 tests. After integrating M21 through `59b001eb`, full `check.sh` R4 passed: 81 Rust result blocks, 285/285 UI test files, 3487/3487 tests, typecheck, fmt, clippy and traceability. All 310 changed values were read; existing keys, placeholders and M21 test logic are preserved. Rust tray/notification wording was checked; `ui_heartbeat.rs` is not present yet. No runtime, layout, colour or dependency change.

> NOTE (QA, CEO 23:38/23:43/23:45): the CEO ran the FakeApi captures; M20B viewed all 552 originals and eight native-size details. The 124 rail-badge clip reports are accepted. Lazy Database loading, empty-scenario onboarding and ambiguous locators made some captures incomplete; the CEO owns the ten-scene retake on the REVIEW commit, in a separate `T01-r1` folder before merge. Forced colours belongs to T04. Reduced motion, visible focus and synthetic IME checks passed; native Windows IME and screen-reader speech were not tested. The original captures remain unchanged; final QA approval is pending that retake.

**Files:**
- `ui/src/i18n/vi.ts` and `ui/src/i18n/en.ts`.
- `ui/src/i18n/settings/*.{vi,en}.ts` and `ui/src/i18n/db/*.{vi,en}.ts`: strings only (the Database strings moved to
  `i18n/db/` with M17; `i18n/index.ts` loads `settings/` and `db/index.ts` loads `db/`).
- `ui/src/i18n/i18n.test.ts`.
- `crates/ac-core/tests/source_guards.rs`.
- `docs/design/GLOSSARY.md`: distinguish the Database server from the app's hosts (CEO review r0).
- Tests that pin a changed string: update the expected text only.

**Depends:** T00.

**Interfaces:**
- **`i18n.test.ts::vi_strings_follow_the_glossary`** checks every vi value (`vi.ts`, `settings/*.vi.ts` and
  `db/*.vi.ts`). It fails on:
  - a banned form from Appendix B. Each entry is `{ pattern, use, allow?: Key[] }`, and the list lives in the test.
  - an old-style tone mark, matched by `/(?:[òóỏõọ][ae]|[ùúủũụ]y)(?!\p{L})/iu`. For example hủy → huỷ, xóa → xoá, khỏe → khoẻ, Khóa → Khoá. There were 15 hits on 26/11/2026; the NOTE
    records the count on the task's base.
  - `«` or `»`. Use “ ” instead.
  - a key combo written `Ctrl K`. Write `Ctrl+K` instead.
- **`source_guards.rs::notice_keys_are_translated`** collects every `"notice.…"` literal in the non-test code of `crates/ac-core/src` and `src-tauri/src`. Each key must have a value in vi (`vi.ts` or a `settings/*.vi.ts`) and in en.
  - Red on six keys (CEO inventory correction, 27/11):
    - `notice.base_refresh_failed` (`sessions/hooks/worktree.rs:82`). It is shown raw by `noticeText()` (`features/chat/group.ts:440`).
    - `notice.aim_invalid_problem`, `notice.aim_invalid_peers` and `notice.aim_invalid_round_limit` (`meeting/model.rs:58,65,68`). These are `CoreError::Invalid` payloads that M12's UI will translate.
    - `notice.sw_mode_mapped` and `notice.sw_resume_failed` (`sessions/runtime_chat/mod.rs:1929,1958`), from dormant M15. Translate them without a guard exception or a runtime/parser change.
- **The rule comment at line 4 of `vi.ts`** becomes:

  > Address the user as "bạn". Keep in English: agent, commit, push, merge, worktree, repo, model, token, test, build. Translate: branch → nhánh, file → tệp, app → ứng dụng, install → cài.

- **The renames:** the "Strings to change first" table in Appendix B, plus every hit of the guard. That is about 150 strings (C1).
- **Vietnamese written in Rust** (`src-tauri/src/tray.rs`, `notify.rs`, `ui_heartbeat.rs`) is outside the guard: check
  it against the glossary by hand and list what changed in the NOTE.

- [x] **Failing tests** (`// S-VI-8`):
  - the two guards, red on today's strings, with the counts listed in the NOTE;
  - `notice_base_refresh_failed_reads_as_a_sentence` (`noticeText`).
- [x] **Verify:**
  - `npm --prefix ui test -- src/i18n src/features/chat/group`
  - `cargo test -p ac-core --all-features --test source_guards`
  - `npm run check`

**Benchmark:** GitHub Desktop and VS Code keep one term per concept in each language pack. Here a test keeps the terms consistent.

---

### Task M20-T01b (U+R): The app is called Termplex

**Where it is today:** the window, the title bar, the installer, the notifications, the quit dialog, onboarding,
Settings › Giới thiệu and the diagnostics file all say "Agent Console", a name the README calls temporary. The user named
the app **Termplex** on 26/11/2026 and asked on 27/11/2026 for it in the first release. The icon is already in the repo
(`assets/app-icon.png`, commit 23e9bae0).

**Files:**
- Name constants: `ui/src/app/constants.ts` (`APP_NAME`); `src-tauri/src/notify.rs` (`APP_NAME` and its test).
- Config: `src-tauri/tauri.conf.json` (`productName` and the window `title`); `ui/index.html` (`<title>`).
- Rust strings:
  - `src-tauri/src/main.rs:304` (the `expect` text);
  - `crates/ac-core/src/diagnostics.rs` (the file header and the `agent-console-diagnostics-` name prefix);
  - `crates/ac-core/src/pgclient/connect.rs` (`application_name`);
  - `crates/ac-core/src/team/hooks.rs` (`DENIED`, `DENY_BODY`).
- Tests that pin the name, expected text only:
  - UI: `ui/src/spec.test.tsx`, `ui/src/a11y.test.tsx`, `ui/src/i18n/i18n.test.ts`, `ui/src/app/App.startup.test.tsx`,
    `ui/src/app/App.a2a.test.tsx`, `ui/src/app/QuitConfirm.test.tsx`;
  - UI features: `onboarding/OnboardingDialog.test.tsx`, `onboarding/SetupGuide.sg.test.tsx`,
    `settings/AboutSection.test.tsx`, `settings/AccountsSection.test.tsx`, `accounts/AccountDialogs.test.tsx`,
    `settings/panes/appearance/Appearance.tray.test.tsx`, `settings/panes/general/general.test.tsx`;
  - Rust: `crates/ac-core/tests/team_hooks.rs`, `crates/ac-core/tests/pgclient_{export,live,run}.rs`, and the
    diagnostics test if it pins the header.
- New guard: `crates/ac-core/tests/source_guards.rs::old_app_name_is_gone`.
- Docs: `README.md` (title and status line), `AGENTS.md` (first line).

**Depends:** T01 (both change pinned strings and `i18n.test.ts`). **Flags:** the installer's name; M22 checks the built
installer.

**Behaviour:**
- Every place a user sees the app's name says **Termplex**:
  - the window title (taskbar, Alt+Tab) and the title-bar brand;
  - the installer, the Start menu and Apps & features;
  - notifications, the quit dialog, onboarding and Settings › Giới thiệu;
  - the diagnostics file's name and header;
  - the name PostgreSQL shows for the app's connections (`application_name`).
  - Agents read "Denied by the user in Termplex".
- **Unchanged**, because changing them would lose the user's data or break what already works:
  - the identifier `com.agentconsole.app`, and so the data folder, the settings, the sessions, the single-instance lock
    and the notification id (`notify.rs` `app_id()` reads the identifier, `:202`);
  - `agent-console.db`, the backups `agent-console-v…`, the log file names and the credential target
    `agent-console:db:<id>` (a new target would lose every saved database password);
  - the SSH key comment `agent-console` (keys already on hosts carry it);
  - the Codex `clientInfo.name`, the Cargo and npm package names, and so the exe name. Believed, not checked: Tauri 2
    names the exe after the Cargo package unless `mainBinaryName` is set. M22 checks the built installer.
- Strings take the name from `APP_NAME`; no translation writes it out.
- An "Agent Console" install from an earlier build is not upgraded in place: the installer files its folder and its
  Apps & features entry under the product name, so the user removes the old entry once (M22's release notes say so).

**Interfaces:**
```ts
// ui/src/app/constants.ts
export const APP_NAME = "Termplex";
```
```rust
// src-tauri/src/notify.rs
pub(crate) const APP_NAME: &str = "Termplex";
// src-tauri/tauri.conf.json: "productName": "Termplex"; app.windows[0].title "Termplex"; "identifier" unchanged
```

> NOTE (M20B, 28/11/2026): actual RED on a408a0ba: 13 UI files, 170 tests (19 failed, 151 passed), all old-name assertions; source_guards 6 passed/1 failed (8 shipped paths), team_hooks 21 passed/1 failed (old denial text), no compile failure. CEO 01:29 allowed other files first and deferred main.rs until T04a MERGED f0669ae7; that main was fast-forwarded with all 27 own file hashes preserved, then only its expect text changed. Named GREEN: Rust 7+22 passed; UI 51 files/678 tests. Full check PASS: 81 Rust result blocks, 287/287 tracked UI files, 3502 tests, fmt/clippy/typecheck/scripts/traceability; own PDB/incremental/processes/locks all 0 at END 03:01. Three code/copy/UX self-reviews in work/m20b/t01b-dev.md. Text-only screenshot exception applies; installer/exe/upgrade checks stay with M22. README title/status and AGENTS product introduction changed; its generic instruction heading stays as it is. TRACEABILITY and ROADMAP record the required task evidence.

- [x] **Failing tests** (`// S-VI-14`):
  - `source_guards.rs::old_app_name_is_gone`: no "Agent Console" in the non-test code of `crates/ac-core/src`,
    `src-tauri/src` and `ui/src`, in `src-tauri/tauri.conf.json` or in `ui/index.html`; and `tauri.conf.json` still has
    `"identifier": "com.agentconsole.app"`. Red today.
  - `i18n.test.ts`: `t("app.name")` is "Termplex". Red today.
  - The pinned tests above expect "Termplex".
- [x] **Verify:**
  - `cargo test -p ac-core --all-features --test source_guards --test team_hooks`
  - `npm --prefix ui test -- src/i18n src/app src/spec.test.tsx src/features/onboarding src/features/settings src/features/accounts`
  - `npm run check`

**Review:** nothing on the Unchanged list moved: the diff has no `identifier`, `.db`, keyring or `sshkey` line.

**Benchmark:** VS Code and Windows Terminal show one product name in the window, the installer, Start and notifications,
and keep their app id across renames.

---

### Task M20-T02 (U): Tokens, fonts, contrast

> NOTE (CEO visual QA 11:07, 28/11/2026): 616 screenshots have no scene failure or new clipping, but the light primary fill #2bb5e0 is only 2.03:1 as text on the selected sidebar row. Fix the six existing primary-as-ink rules in `features/sidebar/cards.css`, `features/hosts/host-panel.css` and `features/settings/panes/setup-guide/setup-guide.css`: text uses --link, marks use --selection-mark. These named feature CSS files are an explicit exception to T02's file list. Extend the actual drawn-colour PAIRS and forbid primary ink/edges outside ui/primitives.css; see RED before the fix, then GREEN and the UI-only check. CEO re-shoots the changed scenes and Vietnamese mono text before the merge gate. T02 remains open until that review.

> NOTE (CEO 11:25, 28/11/2026): `ui/src/features/onboarding/SetupGuide.sg.test.tsx:101` is an expected-string-only exception: pin the approved checked-tile border to --selection-mark instead of --primary, leaving all layout, focus and forced-colors assertions unchanged. The first post-QA full UI run found exactly this old pin (288 files, 3509 tests, 1 fail / 3508 pass); focused GREEN then passes all 3 files / 73 tests (5.96s). The contrast RED before CSS changes failed both files by assertion (2 fail / 51 pass), and its two-file GREEN passed all 53 tests.

> NOTE (CEO 03:51, 28/11/2026): the original input/control-border alias was wrong (only 1.34:1 on card). Keep input decorative and control-border separate at dark #737373/light #838383; retain the existing 3:1 test. Update DESIGN_SYSTEM values/contrast and T03's off-switch note. Extra TerminalSettings.test.tsx:373 expected ANSI red may change from #cc0000 to #f26d6d ONLY AFTER open M21-T04b MERGED and latest main integrated; no REVIEW until the whole tree is green.


> NOTE (T02 font provenance, 28/11/2026): Google Fonts CSS requested with Edge User-Agent; exactly latin, latin-ext and vietnamese variable weight 100-800 subsets. OFL is from JetBrains/JetBrainsMono. Asset URL and SHA-256:
>
> - JetBrainsMono-latin.woff2 | https://fonts.gstatic.com/s/jetbrainsmono/v24/tDbV2o-flEEny0FZhsfKu5WU4xD7OwE.woff2 | SHA256 18be452724bfdc236c074ca94a249a7f41a86752c7d04ab258ce9ed5651f6a7e | 40404 bytes
> - JetBrainsMono-latin-ext.woff2 | https://fonts.gstatic.com/s/jetbrainsmono/v24/tDbV2o-flEEny0FZhsfKu5WU4xD1OwG_TA.woff2 | SHA256 79bfdab9ba467e26eea4122e6f2567e188dd8a09a8c730d501fc487c4ab99c6e | 15196 bytes
> - JetBrainsMono-vietnamese.woff2 | https://fonts.gstatic.com/s/jetbrainsmono/v24/tDbV2o-flEEny0FZhsfKu5WU4xD0OwG_TA.woff2 | SHA256 2288795da89dd97e648954b96e22b4501bd85dfc453264460b252f888b582ca2 | 7504 bytes
> - OFL-JetBrainsMono.txt | https://raw.githubusercontent.com/JetBrains/JetBrainsMono/master/OFL.txt | SHA256 a76abf002c49097d146e86740a3105a5d00450b1592e820a1109a8c5680cd697 | 4399 bytes

> NOTE (T02 measured light contrast, 28/11/2026): first named run found 21 light PAIRS below 4.5:1, plus destructive/card at 4.3883:1. Per the task permission, darken light values only: destructive/destructive-text #dc2626 -> #bc2020 (4.5119:1 on its 14% error tint); question text #c2410c -> #be3f0b (minimum 4.5490:1); working/warning/warning-text #a16207 -> #9a5d06 (minimum 4.5061:1). Dark values and every threshold stay unchanged; Appendix A records these final values.

> NOTE (T02 evidence, 28/11/2026): actual initial RED: tokens/a11y 2 files, 52 tests, 7 assertion failures and 45 passes (17.00s). After implementation, named styles/a11y/terminal plus the approved TerminalSettings pin: 14 files, 267 tests, 2 light-contrast failures and 265 passes (20.08s). Authorized light darkening above then passes all 14 files / 267 tests (19.66s), including font bundling, ligatures and ANSI. Full UI check subsequently passed (see final validation NOTE). Per CEO 04:20, no merge tonight: every-main-screen screenshots and CEO visual review are pending for the morning; task remains open.

> RESOLVED (CEO 05:13/05:23, focused verification subsequently passed): historical T02 full gate 05:12 28/11/2026: 288 UI files / 3508 tests, 4 failures. primitives.test.tsx:42 pins the old ring RGB (needs approved expected-only exception). Existing background contrast proves dark destructive text on 90% card over white is 4.1405:1 (<4.5); dark palette is fixed. Asked CEO to raise the three equal dark plate alphas minimally, preserving palette and thresholds. Light glyph on a selected row is 2.9356:1 (<3), covered by task permission to darken light values. No full-green or completion claim.

> NOTE (CEO 05:13/05:23, T02 wallpaper proof): approved expected-ring-only + comment in primitives.test.tsx; approved background.contrast.test.ts arrays gain meta text and warning/sleeping/selection marks. Expanded actual RED: 3 files / 18 tests, 2 failures and 16 passes (2.87s): dark meta over white 4.3028:1; light meta on the conservative selected surface 4.4334:1. Keep dark palette except the explicitly authorized minimal meta adjustment #858c97 -> #888f9a (+3/channel; +2 gives 4.4608, +3 gives 4.5191 on the 93% card over white). All three dark plate alphas become 93%, light stays 97%; this amends the old bg-alpha preservation line in T20. A 95% plate was rejected to retain wallpaper visibility. SPEC S-BG-5 dark range becomes about 80%-93%. Authorized light darkening: meta #646b76 -> #626974 (-1 gives 4.49968, -2 gives 4.56715) and question glyph #ea580c -> #e7570b (3.00376). All thresholds, other dark palette values, plate formulas and user transparency settings stay. Appendix A contains the final values. Expanded GREEN and full check subsequently passed (see final validation NOTE); morning QA remains mandatory.

> NOTE (T02 final night validation, 05:30 28/11/2026): expanded named GREEN passes 16 files / 278 tests (21.61s). UI-only full check.sh passes 18 script tests, typecheck, all 318 requirements covered or accepted, and exactly all 288 HEAD UI test files / 3508 tests (178.82s; 192.17s including other checks), exit 0. This includes exact 93%/97% plate pins and every expanded opaque/wallpaper pair. Rust is unchanged and skipped by the permitted UI-only gate. S-BG-4 also states the new 93% dark default, matching S-BG-5 and the approved uniform-alpha change. No screenshot or visual-review PASS is claimed: CEO owns the full morning QA pass (all main views, sizes, themes, languages, Vietnamese marks), so T02/ROADMAP stay open and this branch is WIP only; no merge tonight.

**Files:**
- `ui/src/styles/tokens.css`, `ui/src/styles/fonts.css` and `ui/src/styles/base.css`.
- Tests: `ui/src/styles/tokens.test.ts`, `ui/src/a11y.test.tsx` (PAIRS).
- `ui/src/features/terminal/theme.ts` (ANSI palette).
- Decision 1: `ui/src/assets/fonts/JetBrainsMono-{latin,latin-ext,vietnamese}.woff2` and `ui/src/assets/fonts/OFL-JetBrainsMono.txt`.
- Any CSS file that reads a removed or renamed token: rename only.

**Depends:** T01b (both change `a11y.test.tsx`).

**Interfaces:**
- **Tokens:** Appendix A, token by token, for dark and light.
  - New tokens: `--chrome`, `--meta-foreground`, `--separator`, `--selection-mark`, `--agent-sleeping`, `--code-surface`, `--need-fill`, `--need-ink`, `--need-surface`, `--need-border`, `--need-border-soft`, `--need-track`, `--kbd-bg` and `--kbd-border`.
  - `--unread` is removed. Its uses read `--agent-question` instead, because an unseen turn counts as "needs you" (S-GL-7).
- **Fonts:**
  - `--font-mono` becomes `"JetBrains Mono", "Cascadia Mono", Consolas, ui-monospace, monospace`.
  - `fonts.css` declares the three subsets with `unicode-range` and `font-display: swap`.
- **base.css:**
  - `html { font-variant-ligatures: none }`. Code ligatures are off everywhere, so `--` never turns into a dash.
  - A `.num { font-variant-numeric: tabular-nums }` utility for counts in Geist.
- **Contrast:**
  - `a11y.test.tsx` PAIRS gain every text and mark token on every surface it is drawn on (the "Pairs" list in Appendix A).
  - A light value may be darkened until its pair passes, but never lightened. Write the final value back into Appendix A.
- **Terminal:** the palette in Appendix A, the same in both themes (S-VI-7).

- [x] **Failing tests** (`// S-VI-1`, `// S-VI-3`, `// S-GL-9`):
  - `tokens.test.ts` expects the Appendix A values (red before the change);
  - the new `a11y` PAIRS;
  - `fonts_bundle_mono_with_licence`;
  - `ligatures_are_off`;
  - `terminal_palette_matches_appendix_a`.
- [x] **Verify:**
  - `npm --prefix ui test -- src/styles src/a11y.test.tsx src/features/terminal`
  - `npm run check`
  - Screenshots of every main screen, because the whole app changes colour here.

**Benchmark:** Ghostty and Warp publish their palette as one table, and VS Code's Dark Modern passes 4.5:1 on its main surfaces. Here the pairs are tested on every surface.

---

### Task M20-T03 (U): Primitives in the new look

> NOTE (CEO 13:31, 28/11/2026): `ui/src/windows.test.ts:35` is an expected-token-only exception: the selected segment hover/press assertion now pins `--accent`, as R5 requires, instead of the old `--background`. The observed UI check had 3560 passing tests and only this assertion failing. Keep the selector, the hover/press check and all forced-colors/Windows assertions unchanged.

> NOTE (CEO visual QA 13:01/13:06, 28/11/2026): icon-only ghost buttons keep a transparent border; text ghost buttons keep `--input`. Non-primary buttons use weight 500. Approved extra paths: `ui/src/features/projects/addProject.css` changes `.ap-submit` from width to min-width to fit the Vietnamese primary label; `ui/src/features/settings/settings.css` and the class name only in `primitives/Segmented.tsx` separate segmented controls from underlined tabs, with an accent selection and a 3:1 control edge. Keep forced-colors switch and indeterminate state cues after the themed primitive rules; `base.css` stays unchanged.

> NOTE (CEO 12:39, 28/11/2026): `ui/src/ui/Modal.test.tsx:93,95` is an expected-string-only exception: pin the approved modal radius to `8px` and shadow to `--shadow-floating`. The old radius-lg/shadow-dialog pins failed the first named verification (10 files, 100 tests, 2 fail / 98 pass; the other failure was a new test's computed-unit assertion, corrected separately). Keep all focus, IME, Esc, backdrop and z-order assertions unchanged. The token definitions stay; T03 does not edit tokens.css.

> NOTE (CEO visual QA 11:07, 28/11/2026; T03 work only): the light checked checkbox and on switch currently have --primary as their only state edge (primitives.css:141,160), 2.39:1 on white. T03 must provide a 3:1 state edge. The general .chip-count fill (primitives.css:184) must be neutral: cyan is reserved for primary action, links, selection and focus; only the needs-you count may keep --primary. T06 applies the same rule to Split view counts and rail badges. No primitive code is changed in T02 for these findings.

> NOTE (CEO 03:51, 28/11/2026): use --control-border for the off switch track; --input is decorative and is not a sufficient visible control edge. T02 separates the tokens and preserves its existing 3:1 check.

**Files:**
- CSS: `ui/src/ui/primitives.css`, `ui/src/ui/menu.css`, `ui/src/ui/modal.css`, `ui/src/ui/flash.css`, `ui/src/ui/viewer.css`.
- Components: `ui/src/ui/Tabs.tsx`, `ui/src/ui/Switch.tsx`, `ui/src/ui/ChipLabel.tsx`.
- Tests: `ui/src/ui/primitives.test.tsx`, `ui/src/ui/audit2.test.tsx`.
- After this task, only the DB tags (`db.css:29`) still use `--status-success-bg`; T19 removes the tag and the token.

**Depends:** T02.

**Interfaces (Appendix C §1):**
- **Buttons:** heights stay as in D6 (36 / 32 / 24).
  - Primary: `--primary` with `--primary-foreground`, weight 600.
  - Ghost: transparent with a `--input` border.
  - Danger: `--destructive-text` text with a border. Only the final confirm button is filled.
- **Badges:**
  - no fill;
  - `badge-success`, `badge-warning` and `badge-danger` become a 6px state mark plus `--muted-foreground` text.
- **`.kbd`:** mono 11px, 18px high, `--kbd-bg`, `--kbd-border`, radius 4.
- **Tabs:** the selected tab gets `--foreground` text and a 2px `--selection-mark` underline. Tabs are not pills.
- **Fields:** a `--input` border. On focus, a 1px `--ring` plus a 3px `--ring-halo`.
- **Menus, popovers, modals and toasts:**
  - `--popover`, a `--border` line, `--shadow-floating`, radius 8;
  - a toast shows a state mark, never a coloured fill;
  - a focused menu item gets the hover fill. "›" is reserved for selection, not focus.
- **Switch:** the track is `--control-border` when off and `--primary` when on.
- **`.section-label` (new):**
  - mono 11px, line-height 16px, uppercase, letter-spacing .08em, `--meta-foreground`;
  - `padding-top: 2px`, which is the S-GL-11 room above capitals.

- [x] **Failing tests** (`// S-VI-1`, `// S-VI-3`):
  - `badges_have_no_fill`;
  - `tabs_mark_selected_with_underline`;
  - `kbd_uses_kbd_tokens`;
  - `section_label_is_mono_uppercase_with_room`;
  - `toast_has_no_coloured_fill`.
- [x] **Verify:**
  - `npm --prefix ui test -- src/ui`
  - `npm run check`

**Benchmark:** Linear and VS Code: badges are text with a small coloured mark, and tabs are underlined.

---

### Task M20-T04 (U): State glyphs everywhere

> NOTE (CEO Phong cách 14:27, 28/11/2026): approved extra paths: shared `ui/StateGlyph.css` uses currentColor and never opts out of forced-colour remapping; any system-ink rule follows the normal token rules. `features/palette/palette.css` only loses its obsolete status/spinner rules. `styles/base.css` and `windows.test.ts` only drop `.wst` and `.palette-status` from the forced-colour opt-out list, retaining every other marker. `app/P3Shell.test.tsx` and `features/chat/ChatView.test.tsx` only replace the old status selectors with `svg[data-visual]`, retaining labels and cases; both join Verify.

> NOTE (CEO Phong cách 14:33, 28/11/2026): `needs.ts` stays unchanged (filter, order, count). Queue session rows use statusVisual(session), hence attention/fail only; spawn rows use attention independently of their lead's state. Queue glyphs are aria-hidden beside the request text. The integration case supplies five sessions (one per visual) plus a spawn request with a working lead: exactly three rows, attention/fail/attention, no separate working-lead row, and trigger count equal to row count. The component and the other four consumers cover all five visuals. No state mapping, IPC, dependency or unrelated health-marker changes.

> NOTE (CEO Phong cách 17:19, 28/11/2026): approved extra `ui/src/a11y.test.tsx:391-392`: recognise only the exact trimmed `.state-glyph[data-visual="fail"]` selector as an SVG mark in the existing error-text scan, alongside icons. PAIRS still checks --destructive at 3:1 on every surface; all text thresholds, tokens and compound/descendant-selector checks remain. The first UI check was genuinely red on this one assertion (292 files, 3624 pass / 1 fail); the glyph renders geometry only, never text. Palette options also retain their translated accessible state name and expose that same label as a hover title (S-GL-7).

**Files:**
- New: `ui/src/ui/StateGlyph.tsx` and `ui/src/ui/StateGlyph.test.tsx`.
- `ui/src/features/sidebar/cards.css`: the dots and rings at lines 2–7 are removed.
- The components that draw a state today:
  - `features/sidebar/SessionCard.tsx`;
  - `features/chat/ChatHeader.tsx`;
  - `features/grid/GridPane.tsx`;
  - `features/palette/Palette.tsx`;
  - `features/needs/NeedsQueue.tsx`.
- Their tests.

**Depends:** T03.

**Interfaces:**
```ts
// ui/src/ui/StateGlyph.tsx — one look per StatusVisual (features/sidebar/status.ts)
export function StateGlyph(props: { visual: StatusVisual; size?: 10 | 12; label?: string }): JSX.Element;
// <svg data-visual={visual}>. With a label beside it, the svg is aria-hidden; otherwise role="img" aria-label={label}.
```
- **Shapes (Appendix C §2):**

| Visual | Shape | Colour |
|---|---|---|
| work | a 270° arc that spins; under `prefers-reduced-motion` it is a still arc | `--agent-working` |
| attention | a filled diamond ◆ | `--agent-question` |
| fail | ✕ | `--destructive` |
| done | ✓ | `--status-success` |
| idle | a 1.5px ring ○ | `--agent-sleeping` |

- Under forced colours, the shapes stay and use the system colours.
- The labels stay (S-GL-7): a glyph always comes with text, or with a tooltip where space is short.

- [x] **Failing tests** (`// S-VI-2`, `// S-GL-7`):
  - `each_visual_has_its_own_shape`;
  - `spinner_is_still_under_reduced_motion`;
  - `glyph_keeps_shape_in_forced_colours`;
  - `card_header_pane_palette_queue_use_the_glyph`: render each with a session in every state, and check that no dot or ring class is left.
- [x] **Verify:**
  - `npm --prefix ui test -- src/ui/StateGlyph.test.tsx src/features/sidebar src/features/grid src/features/palette src/features/needs src/features/chat/ChatHeader`
  - `npm run check`

> NOTE (M21U, 28/11/2026): actual RED was 45 assertion failures against an empty SVG/CSS stub and the five unchanged consumers; the palette hover-title requirement then failed 10 assertions before implementation. Expanded named GREEN passed 40 files / 544 tests. Corrected UI-only `check.sh` passed 18 script tests, typecheck, all 318 requirements covered or accepted, and all 292 UI test files / 3625 tests (179.72s). Rust is unchanged and skipped by the allowed UI-only gate. Visually reviewed 104 scene images plus 16 settled palette images, 1440x900 and 960x600, light/dark, vi/en, including forced colours and reduced motion. All five keyboard-selected forced-colour glyphs use the row's system ink with automatic remapping; the working arc stops under reduced motion. No page error, horizontal overflow or obsolete status marker. Existing labels, status/unread mapping and queue eligibility/order/count remain. No dependency, timer, subscription, IPC or new user-visible string.

**Benchmark:** GitHub Actions and Linear give each state its own shape and colour, so states read without colour. Here that is one component.

---

### Task M20-T05 (U): Title bar, status ledger, layout rules

> NOTE (CEO 'Phong cách', BOARD 30/11 11:08): APPROVED round 2 at `ecfb7039`, with 2x titlebar/ledger crops and all 116 round3 shots. Provider icons are muted 12px; normal awake/monitor decoration is removed while warning glyphs remain. Visible needs labels match their accessible names in vi/en, including English singular. The leading 1ch space for a single digit is accepted under DESIGN_SYSTEM C1's stable count box. Geometry, overlay, canonical needs count, error target, forced colours and focus remain approved. Final lane UI-only gate: 293 files / 3647 tests, typecheck and TRACE319/0 missing PASS; Cargo skipped under the approved UI/docs-only gate. The sidebar failure edge stays deferred to T21. Docs closed; CEO merge gate pending, no self-merge.

> NOTE (CEO 'Phong cách', BOARD 30/11 10:35, review round 1): add muted 12px provider icons and remove keep-awake/monitor icons; right-align the stable count slot; use `needs.button` for both visible and accessible labels, with English singular, removing `look05.needs`. SPEC §26 amends S-TEAM-4. Extra locale paths `ui/src/i18n/{vi,en}.ts` follow this label correction. `MeetingView.terminal.test.tsx` and `StateGlyph.test.tsx` may receive literal locator changes only if needed; where both pills render, scope to banner/contentinfo. Queue focus and eligibility stay unchanged.
>
> NOTE (CEO 'Phong cách', BOARD 30/11 10:43): the monitor removal above applies only to its decorative normal-state icon. Keep the alert glyph when reasons exist so warning/error states do not rely on colour alone. In extra path `StatusBar.monitor.test.tsx`, add only one no-SVG assertion to an existing normal-state test; keep the disk/alert glyph assertions unchanged.

> NOTE (CEO 'Phong cách', BOARD 28/11 17:48): approved extra paths `ui/src/state/ui.ts`, `ui/src/features/grid/SplitView.tsx` and its test, `ui/src/app/P3Shell.test.tsx`, `ui/src/features/details/DetailsPane.test.tsx`, and statusbar `chips.test.ts` / `StatusBar.test.tsx`. A typed, nonpersistent grid target clears the host filter and reapplies repeated ledger clicks; errors open the need pill with errors first, while manual pills retain their existing order/filter behavior. Titlebar/ledger trigger variants reuse NeedsQueue's local popover and focus, with no global queue state. No layout.ts change is needed.
>
> NOTE (CEO 'Phong cách', BOARD 30/11 09:42): the approved D1/D2 images and the Interfaces below bind the ledger order. SPEC S-VI-6 and Appendix D had a copy slip; corrected in this task: providers only on the left, keep-awake first on the right. `docs/product/SPEC.md` is an approved extra path for this correction only.
>
> NOTE (CEO 'Phong cách', BOARD 30/11 09:51): four regression extras approved: `ui/src/features/needs/NeedsQueue.test.tsx` for the two cross-surface count assertions (queue/focus assertions retained); `ui/src/app/Shell.test.tsx` for the titlebar Settings entry, theme persistence through Appearance and the scoped sidebar Settings locator; `ui/src/app/ErrorBoundary.test.tsx` for only two scoped Settings locators, keeping crash/recovery assertions; `ui/src/styles/base.css` for only `.provider-track i` in the existing forced-colours allowlist. Forced-colours screenshots must show the bars.
>
> NOTE (CEO 'Phong cách', BOARD 30/11 09:54): needs-you is `needsCount(sessions, requests)` everywhere, errors included, matching S-TEAM-4 and D1. The separate error button is an additional count/target, not a subtraction from the queue. This supersedes the earlier interpretation of errors counted apart; SPEC S-UX-9 is corrected here. The two cross-surface tests compare displayed title/ledger counts directly, including the error and eligible-spawn fixtures, without recalculating queue eligibility.
>
> NOTE (CEO 'Phong cách', BOARD 30/11 10:00): `ui/src/app/App.a2a.test.tsx` gets only the Ctrl+N expectation correction, keeping all Git-recheck assertions. The first CSS test in `ui/src/features/statusbar/StatusBar.a2b.test.tsx` checks the border inside the fixed 24px border-box footer; all overflow/no-translateY/focus assertions remain. Segments stretch to the footer content box rather than using a magic 23px height; real-browser geometry must prove no child overflow.
>
> NOTE (CEO 'Phong cách', BOARD 30/11 10:07): defer the crashed-sidebar edge to M20-T21: with the sidebar collapsed, M21's error fallback still takes 272px, so 1280 - 272 - 340 = 668px when Details docks. Preserve that fallback and Retry. A bounded follow-up can track Sidebar boundary failure in App via `onError`, add an optional `onRetry` callback to clear the layout flag (also clear it when Settings unmounts Sidebar), and let Details dismissal use App's overlay decision. No `ErrorBoundary.tsx` change in T05; see IDEAS.
>
> NOTE (CEO 'Phong cách', BOARD 30/11 10:15): `ui/src/spec.test.tsx` changes only its two shell contracts to 40px, Ctrl+K and exactly one Settings button with no theme button; all drag, branding, window-control, language and 272/60/340/24px assertions stay. SPEC §26 explicitly amends S-SH-1/2, and the plan header lists them; the original SPEC §1 is retained.

> NOTE (CEO review of M20-T01, 28/11): T01 writes key combos as Ctrl+X in the strings, and the chat empty state already shows `Ctrl+N` (`p4.empty.shortcut`). Two chips still hard-code a space: `App.tsx:279` `Ctrl N` and `TitleBar.tsx:37` `Ctrl K`. Write `Ctrl+N` and `Ctrl+K`.

**Files:**
- App shell: `ui/src/app/App.tsx` (the grid; M21-T08a's error boundaries stay), `ui/src/app/TitleBar.tsx`,
  `ui/src/app/titlebar.css`, `ui/src/app/layout.css`.
- Status bar (`ui/src/features/statusbar/`): `StatusBar.tsx`, `MonitorChips.tsx`, `chips.ts`, `statusbar.css`, and `StatusBar.counts.test.tsx` (new, from M18-T06).
- Needs queue: `ui/src/features/needs/NeedsQueue.tsx`, `ui/src/features/needs/needs.css`.
- Details: `ui/src/features/details/DetailsPane.tsx` and `ui/src/features/details/overlay.ts` (new).
- New strings: `ui/src/i18n/settings/look05.{vi,en}.ts`.

**Depends:** T04. **Takes over** M18-T06 (S-UX-9).

**Interfaces:**
- **Grid:**
  - rows 40px / 1fr / 24px (the top row was 42px);
  - columns: sidebar `--sidebar-w` (272, resizable as today; 60 when collapsed) / 1fr / details 340.
- **Title bar (Appendix C §3):**
  - Left: the brand, a "›" tile plus `APP_NAME` (Termplex since T01b).
  - Centre: a 460×28 command box, "Tìm phiên, dự án, cài đặt…" plus `Ctrl+K`, which opens the palette.
  - Right:
    - the "◆ n cần bạn" pill, which opens the needs queue; orange glyph, grey text, hidden at 0;
    - the settings button;
    - the window controls.
- **Status ledger (S-VI-6, Appendix C §4):**
  - One mono line of segments separated by `--border` rules.
  - Left: one segment per provider (name, a 36×4 usage bar, %). The bar turns `--agent-working` at 80% or more.
  - Right, in this order:
    - "Giữ máy thức: Tự động";
    - "CPU 11% · RAM 12/32 GB";
    - the S-UX-9 buttons "↻ 3 đang chạy" and "✕ 1 lỗi", each hidden at 0;
    - last, the one solid block "◆ 2 cần bạn" (`--need-fill` / `--need-ink`). It opens the queue on its first item.
  - The behaviour and tests of M18-T06 (each count opens its target) come along unchanged.
  - Room stays for M18-T21's "Hôm nay ≈ 0,84 US$" segment.
- **`overlay.ts`:**
  - `export const DETAILS_W = 340, MAIN_MIN = 760;`
  - `export function detailsOverlays(windowWidth: number, sidebarWidth: number): boolean`, which returns `windowWidth - sidebarWidth - DETAILS_W < MAIN_MIN`.
  - `DetailsPane.tsx` uses it on resize in place of `DETAILS_OVERLAY` (`DetailsPane.tsx:27`, `(max-width: 1099px)`).
  - The overlay starts under the 48px session header, so the header's Details toggle (and VS Code, dev-server links) stays visible and closes it. Reference: `docs/design/identity/D4-cua-so-nho.png`.

- [x] **Failing tests** (`// S-VI-6`, `// S-UX-9`, `// S-VI-9`):
  - `ledger_segments_in_order_zero_hidden`;
  - `only_the_need_block_has_a_fill` (`statusbar.css`);
  - the M18-T06 tests: counts split, each opens its target, focus ring;
  - `details_overlays_when_main_under_760`, with these cases:

    | Window | Sidebar | Main width | Details |
    |---|---|---|---|
    | 1280 | 272 | 668 | overlay |
    | 1440 | 272 | 828 | docked |
    | 1280 | 60 (rail) | 880 | docked |

  - `command_box_opens_palette`.
- [x] **Verify:**
  - `npm --prefix ui test -- src/features/statusbar src/features/details src/features/needs src/app`
  - `npm run check`
  - The CEO checks the main column at 1280×720 with the details pane open.

**Benchmark:** the status lines of tmux and Zellij (one line), VS Code's status bar (every item clickable) and Linear's command box. Here every segment leads to where it is answered.

---

### Task M20-T06 (U+R): Sidebar

> CLOSED (CEO 'Phong cách', BOARD 30/11 16:23): visual review approved at product commit `90bcb88c`; main `57e9440f` merged before docs closure. The needs pill is neutral in the expanded sidebar and rail; only its attention glyph carries state colour (supersedes the 28/11 note below). One host-health marker counts issue kinds; full descriptions remain in the tooltip and accessible name. Today's sessions show HH:mm; older sessions show dd/MM (vi) or short month/day (en), with full hidden date/time. Three healthy hosts move the session list up 52px in all four language/theme combinations; rows measure 28px, or 44px with detailed metadata. Sidebar 209 PASS and current-source focused 76 PASS; Rust 81 suites/2570 PASS/32 ignored plus clippy carried by CEO 15:03. UI-r3 has 3677 PASS and one known T15c race FAIL (unchanged TerminalSettings file alone: 56 PASS), explicitly carried by CEO 15:56; raw failing results are retained. Final full Rust/UI merge gate belongs to CEO.

> NOTE (CEO 'Phong cách', BOARD 30/11 11:23): approved extra paths `ui/src/state/settings.ts` (DEFAULT_SIDEBAR), `ui/src/ipc/seed.ts`, `ui/src/bindings.test.ts` and `ui/src/state/sessions.test.ts`, adding only `hosts_collapsed: false`. Each row has a 28px first line with glyph/title/mono time; detailed rows with metadata keep today's muted second line and 44px total height, content and order unchanged. Compact rows keep today's inline chips. The selected fill and `›` mark apply in both layouts. Record the three-host session-list Y before/after and 28/44px heights in vi/en.

> NOTE (CEO visual QA 11:07, 28/11/2026): coordinate with T03's neutral .chip-count: Split view and rail counts must not turn cyan merely because --primary changed. Under S-VI-1 only the needs-you count may retain --primary; other counts stay neutral. This is deferred T06 work, not an extra T02 implementation.

**Files:**
- Sidebar (`ui/src/features/sidebar/`): `Sidebar.tsx`, `HostsSection.tsx`, `WorkspacesHeader.tsx`, `ProjectRow.tsx`, `SessionCard.tsx`, `sidebar.css`, `cards.css`.
- `ui/src/state/ui.ts`.
- Rust and bindings: `crates/ac-core/src/model.rs` (`SidebarPrefs.hosts_collapsed: bool`, `#[serde(default)]`) and the regenerated `ui/src/bindings/SidebarPrefs.ts`.
- Their tests.
- New strings: `ui/src/i18n/settings/look06.{vi,en}.ts`.

**Depends:** T04. If M21-T05b (`Session.stalled_since` in `model.rs`) merges first, rebase and run `export_bindings`
again.

**Interfaces:**
- **Rows:**
  - 28px; section labels use `.section-label`;
  - the selected session row gets `--sidebar-accent` and a "›" in `--selection-mark` at its left edge (S-VI-4);
  - each row has a glyph (T04), the title and a mono time.
- **Hosts (amends S-SB-2):**
  - One 28px row per host: icon, name, two 24×3 bars (CPU, RAM) in `--meta-foreground`, and the session count.
  - The numbers are in the tooltip and the aria-label: "CPU 11%, RAM 38%".
  - The section header collapses the list. The state is remembered in `SidebarPrefs.hosts_collapsed`.
- **Project monograms:** `--hover-fill` with `--muted-foreground` text, as in the mock. A project colour, when the user has set one (T18), tints only the letter.
- **Nav items:** "Xem song song" (badge: the need count as "◆ n") and "Cơ sở dữ liệu".

- [x] **Failing tests** (`// S-VI-4`, `// S-VI-9`, `// S-SB-2`):
  - `host_row_is_one_line_with_two_bars`;
  - `host_numbers_in_tooltip_and_label`;
  - `hosts_section_collapses_and_remembers` (fake API: the prefs are saved);
  - `selected_session_has_the_mark`;
  - `monogram_is_neutral_without_colour`;
  - Rust `sidebar_prefs_default_hosts_expanded` (an old JSON without the field loads).
- [x] **Verify:**
  - `npm --prefix ui test -- src/features/sidebar`
  - `cargo test -p ac-core --all-features sidebar_prefs`
  - `cargo test -p ac-core --all-features export_bindings`
  - `npm run check`
  - The CEO checks that, with 3 hosts, the session list starts at least 50px higher than before.

**Benchmark:** VS Code's explorer (22px rows, collapsible sections) and Linear's sidebar (selection is a fill plus a mark).

---

### Task M20-T07 (U): Transcript

> NOTE (CEO visual QA 13:01, 28/11/2026): toolbar text actions are drawn without a box in the mock; decide here (code block Copy and Open in Database). T03 does not add a variant.

> NOTE (CEO 'Phong cách', M21-T11 audit, 28/11/2026): `Transcript.tsx:141` keeps the empty state (Chưa có tin nhắn, with Viết tin nhắn and Tạo phiên mới) while the session's first message is pending or uncertain (M21-T06b's `PendingSend`), so the chat says it has no messages under the one the user just sent. Hide the empty state while a send is pending, with a test.

**Files:**
- Chat (`ui/src/features/chat/`): `Transcript.tsx`, `MessageBubble.tsx`, `ToolRunGroup.tsx`, `group.ts`, `TurnReceipt.tsx` (new), `TaskCard.tsx`, `UnknownRow.tsx`, `PendingSend.tsx` (M21-T06b: a message being sent uses the same "›" block, dimmed), `chat.css`.
- Their tests.
- New strings: `ui/src/i18n/settings/look07.{vi,en}.ts`.

**Depends:** T03, and **M21-T01b** (`ToolRunGroup.tsx`: Hiện đầy đủ, Thu gọn, the load error with Thử lại). Keep
M21-T07a's `streaming_reparses_only_the_last_block`.

**Interfaces:**
- **The user's prompt (amends S-CH-2; D3 superseded):**
  - a full-width block with `--card`, a `--border` line and radius 8;
  - a "›" caret in `--selection-mark`, text 14/22.
  - Agent text stays full width, without a bubble.
- **A collapsed tool group** is one 32px mono row that names what ran:
  - the first command, as `$ psql -c …` with an ellipsis, or else the first file edited;
  - then "+2 lệnh" or "+1 tệp" for the rest;
  - the counts of `toolSummary` stay on the right.
  - A failed run shows ✕ and its error line, with a 2px `--destructive` rule on the left.
  - When expanded, each command line is mono 12px on `--code-surface`.
- **`group.ts`:**
  - `export type ReceiptBlock = { kind: "receipt"; item: TranscriptItem; commands: number; files: number; added: number; removed: number };`
  - It is pushed on every `turn_completed`, after the `turn-diff` block.
  - Its counts are the tool items of that turn.
- **`TurnReceipt.tsx`:**
  - Shows "✓ Xong lượt · 1 phút 52 giây · 2 lệnh · 1 tệp +2 −0 · 18.412 token · ≈0,09 US$".
  - Data: the `TurnCompleted` fields `duration_ms`, `input_tokens` + `output_tokens`, and `cost_usd`.
  - A missing field drops its part. Codex reports no cost, so its receipt has no money part.
  - Numbers go through the existing vi/en formatters.
- **File card (`turn-diff`):**
  - an A/M/D letter, the path in mono, `+n` in green and `−n` in red;
  - diff rows on `--diff-add-bg` / `--diff-del-bg` only; no syntax colours (approved 26/11).
- The answered permission line moved to T08, which owns `PermissionCard.tsx` and `QuestionCard.tsx` (`Answered`).

- [x] **Failing tests** (`// S-VI-3`, `// S-VI-4`, `// S-CH-2`):
  - `collapsed_group_names_the_first_command`;
  - `collapsed_group_names_the_first_file`;
  - `receipt_after_every_turn`;
  - `receipt_drops_missing_parts`;
  - `receipt_formats_vi_numbers`;
  - `user_prompt_is_a_block_with_the_mark`.
- [x] **Verify:**
  - `npm --prefix ui test -- src/features/chat`
  - `npm run check`
  - The M16 transcript performance tests stay green.

**Benchmark:** Claude Code CLI and Codex CLI print each command, and Cursor collapses its tool calls. Here the collapsed line still names the command, and every turn ends with a receipt.

---

### Task M20-T08 (U): Composer and permission card

> VERIFIED (30/11/2026): CEO APPROVED product `d137f0a5` (review `work/ceo-phong-cach/m20-t08-review-r2.md`), with required clock fix `026fd46b` (`min-width: 5ch`). Full UI-only review2 exit 0: 300/300 tracked files, 3745 tests PASS (190.98s), scripts 18 PASS, TRACE 323 and typecheck PASS. Focused chat/PromptLine: 38 files, 460 tests PASS (45.41s), before the one-line clock fix; final focused rerun recorded in BOARD. All 168 screenshots personally viewed (84 initial, 12 answered-card reshoots, 64 review-fix shots, 8 pending-status probes), at 1440/960, vi/en, light/dark. CEO independently measured 128px at rest at 1440/1280/960, 19px folder/branch spacing, uncut pending text and 0 page errors. Three self-reviews and RED evidence: `work/m20c/t08-dev.md`. Extra integration paths: `PromptLine.css` shares styling, `PendingSend.tsx` relocates status, `ChatView.viewer.test.tsx` follows semantic grouping and `ChatSettings.test.tsx` types a draft before checking typing hints; existing safety assertions remain. Native IME, screen-reader speech and real WSL/SSH/agent CLIs were not tested.

**Files:**
- Chat (`ui/src/features/chat/`): `Composer.tsx`, `ComposerToolbar.tsx`, `ModeChip.tsx`, `AgentControls.tsx`, `HintLine.tsx`, `PermissionCard.tsx`, `QuestionCard.tsx`, `composer.css`, `toolbar.css`, `permission.css`, `question.css`.
- New: `ui/src/ui/PromptLine.tsx` and `ui/src/ui/PromptLine.test.tsx`.
- Their tests.
- New strings: `ui/src/i18n/settings/look08.{vi,en}.ts`.

**Depends:** T07.

**Interfaces:**
```ts
// ui/src/ui/PromptLine.tsx — the S-VI-5 line, shared by Chat (T08), Terminal (T10) and New session (T13)
export function PromptLine(props: { host: string; dir: string; branch: string | null; right?: ReactNode }): JSX.Element;
// 32px, mono 12px, `--meta-foreground`; dir and branch `--muted-foreground`; parts split by "·" in `--separator`;
// the full worktree path is the tooltip of `dir`.
```
- **Composer (B5-1, Appendix C §6)**, from top to bottom:
  1. `PromptLine`. Its right side shows the live activity while the agent works ("↻ Bash · 0:42"); otherwise it shows "ngữ cảnh 41%". The separate live line above the composer goes.
  2. The input row with the "›" caret.
  3. One toolbar row:
     - the mode, model and effort chips;
     - the attach button;
     - send or stop: 30×30 `--primary`.
- **Key hints (amends S-CH-8):**
  - The key-hint line shows only while the input has text.
  - The state messages ("Trả lời yêu cầu ở trên", the error + "Gửi tin để thử lại") move to the right side of `PromptLine`.
- **Height budget (S-VI-9):** at rest, with an empty one-line input, the composer is at most 128px tall at 1440×900. Today it is about 190px.
- **Permission card (Appendix C §7):**
  - Frame: `--need-surface` with a `--need-border` line.
  - Header, 42px: "◆ Claude muốn chạy lệnh [Bash] · Tự từ chối sau 9:48".
  - The command block in mono on `--code-surface`.
  - The "Lý do" row (exists).
  - Buttons:
    - "Cho phép" (primary) with the `A` key;
    - "Luôn cho phép …", only for the choices the card's `ask.choices` filter keeps today (`allow_always`,
      `allow_for_session`, `allow_with_execpolicy`);
    - "Từ chối" on the right with the `D` key.
  - A 3px `--need-track` bar shows the time left (the countdown exists).
- **`QuestionCard`** uses the same frame.
- **An answered permission** (`Answered` in `PermissionCard.tsx` and `QuestionCard.tsx`) is one line:
  "✓ Bạn đã cho phép · Bash · `cmd`", or "✕ Bạn đã từ chối · …" (moved from T07).
- **M21 stays:** Thử lại when an answer never returns (M21-T06a), the countdown in its own component (M21-T07a), the
  pending-send states (M21-T06b) move to the right side of `PromptLine` with their buttons. The stall notice of
  M21-T05c stays its own block with its two buttons.

- [x] **Failing tests** (`// S-VI-5`, `// S-VI-9`, `// S-CH-8`):
  - `prompt_line_shows_host_dir_branch`;
  - `live_activity_moves_into_the_prompt_line`;
  - `key_hints_only_while_typing`;
  - `state_message_in_the_prompt_line`;
  - `permission_card_keeps_keys_reason_countdown` (existing behaviour, new markup);
  - `countdown_bar_tracks_time_left`;
  - `answered_permission_is_one_line`;
  - M21's `answer_that_never_returns_frees_the_buttons_with_retry` and `countdown_tick_does_not_rerender_the_card`
    stay green.
- [x] **Verify:**
  - `npm --prefix ui test -- src/features/chat src/ui/PromptLine.test.tsx`
  - `npm run check`
  - The CEO measures the composer at 1440×900 and at 1280×720.

**Benchmark:** Claude Code CLI (an input box plus one status line), Warp (input with context chips) and Cursor's composer. Here the composer stays at most 128px and shows where the agent works.

---

### Task M20-T09 (U): Session header and Details pane

> VERIFIED (30/11/2026): CEO APPROVED product `a31e08ca` (review `work/ceo-phong-cach/m20-t09-review-r1.md`). Full UI r3 exit 0: 297/297 tracked files, 3724 tests PASS (184.19s), scripts 18 PASS, TRACE 323 and typecheck PASS. Final screenshots `agent-console-files/screenshots/30-11/M20/T09/r6`: all 120 personally viewed at 1440/1280/960, vi/en, light/dark; three self-reviews in `work/m21u/m20-t09-dev.md`. RED and prior failing raw logs retained. Extra integration paths `ChatView.test.tsx`, `QuestionCard.test.tsx`, `changesShortcut.test.tsx` and `SessionCard.devserver.test.tsx` adapt approved metadata/default-tab behavior and timer scope; assertions remain. Known timer limit: metadata edits restart the wait; an exact `needs_since` is outside this task. Native IME, screen-reader speech and actual SSH/editor launch were not tested.

> NOTE (CEO rulings 30/11/2026 20:00 and 20:09, BOARD; recorded with the T10/T11/T23/T24 plan amendments):
> 1. The header's VS Code button calls `api.hostOpenVscode(session.host_id, worktree.path)` for a session on a WSL,
>    SSH or Docker host: the host panel's M11 command and eligibility (`HostPanel.tsx:83`). `api.openInEditor` is
>    for this computer only, because it refuses a POSIX path. Test `vscode_button_opens_remote_worktree_through_the_host`.
> 2. Dev-server links: at most 2 inline at 1280px and wider, 1 below. The rest sit behind one "+N" ghost button that
>    opens the T03 Menu with every port. The glyph and the needs text never shrink; the title keeps 96px with an
>    ellipsis; agent · model gives way first.
> 3. The header's ghost buttons have no border at rest (draft 2): the header stylesheet sets `border-color:
>    transparent` on its `.btn-ghost`. The T03 contract (text ghost keeps `--input`) stays everywhere else.

> NOTE (CEO visual QA 13:01, 28/11/2026): toolbar text actions are drawn without a box in the mock; decide here (Sleep and Details in the session header). T03 does not add a variant.

**Files:**
- Header: `ui/src/features/chat/ChatHeader.tsx` and the header part of `chat.css`.
- Details: `ui/src/features/details/DetailsPane.tsx` and `details.css`.
- `ui/src/state/ui.ts` (the default tab).
- Their tests.
- New strings: `ui/src/i18n/settings/look09.{vi,en}.ts`.

**Depends:** T04, T05 and T06.

**Interfaces (amends S-CH-1; Appendix C §8):**
- **Header**, 48px:
  - The glyph and the title (14/600).
  - Mono meta: agent · model.
  - On the right:
    - "VS Code": a ghost button with an icon, plus a label at 1280px and wider. It calls `api.openInEditor(worktreePath)` (exists).
    - The dev-server links of this session, such as ":5173 ↗". They come from `state/devservers.ts` filtered by `sessionId`, with the same URL rule the Details pane uses today, and open through `openDevServer(api, host, port)`
      (`state/devservers.ts:68`), which forwards the port of an SSH host first. They are hidden when there is none.
    - The Details toggle.
- **When the session needs you**, the header's right side shows "◆ Cần bạn · đã chờ 0:12" in `--agent-question-text`. This replaces the terminal band removed in T10.
- **Details pane (amends S-DT-2):**
  - It opens on the **Thay đổi** tab. `Ctrl+Shift+G` behaves as today.
  - Tabs are 48px and underlined (T03).
  - Each section has a `.section-label` heading and a rule; `dl` uses 88px / 1fr.

- [x] **Failing tests** (`// S-VI-10`, `// S-DT-2`, `// S-CH-1`):
  - `header_opens_vs_code`;
  - `header_lists_this_sessions_dev_servers`;
  - `no_dev_server_no_link`;
  - `details_opens_on_changes`;
  - `need_text_in_header`.
- [x] **Verify:**
  - `npm --prefix ui test -- src/features/chat/ChatHeader src/features/details`
  - `npm run check`

**Benchmark:** VS Code's editor title actions, Cursor's "Open in…" and the preview link of Vercel and Netlify. Here both are one click from the session.

---

### Task M20-T10 (U): Terminal view

> VERIFIED (01/12/2026): CEO round 1 APPROVED `4965ae92` with required N1, review `work/ceo-phong-cach/m20-t10-review-r1.md`; N1 fixed in `e555d1c6`. Full UI before N1: 302/302 tracked files, 3763 tests PASS (184.17s), scripts 18, TRACE 323 and typecheck PASS. Valid N1 RED failed the missing-border assertion, then original + look10 terminal tests: 2 files, 63 PASS (2.58s). CEO explicitly leaves the final full rerun to the merge gate. All 104 prior successful photos and 4 N1 images/crops personally viewed, with three self-reviews in `work/m21u/m20-t10-dev.md`. N1 at 1440x900, dark/light: line top 844, bottom 876, height 32; x=800 has exactly one border at y=844 and y=876, fill at y=875 (dark border 31,34,39; light 227,230,234). Photos `screenshots/01-12/M20/T10/n1`, pixel report `work/m21u/m20-t10-n1-pixels.json`. Rows x columns at 1440: 51x162 before, 49x160 after. Existing dark-theme guard was green before implementation. Extra integration paths: `RebootDialog.tsx` only renames the maintenance banner class to preserve its existing position/appearance after terminal exit-band removal; `background/surfaces.ts` keeps the renamed banner and new line in the opaque-surface inventory. CEO accepts both that rename and Ctrl+Tab leaving the whole terminal pane. Initial out-of-order N1 attempt is excluded; valid RED2 and GREEN logs remain. No Rust/default-font change; native IME, screen-reader speech and real WSL/SSH/agent/editor launch were not tested.

> NOTE (CEO visual QA 11:07, 28/11/2026): the terminal default is still Cascadia Mono, Consolas, monospace in
> `crates/ac-core/src/settings_blocks/terminal.rs:90` and `ui/src/ipc/seed.ts:42`, so T02's bundled JetBrains Mono does
> not reach xterm by default. Moved to T23 on 30/11/2026 (T23 handles stored values).

> NOTE (30/11/2026, terminal redesign draft 2, Case A; approved by the user: "ừ cũng được"). This text replaces the T10
> of 26/11. Moved out of T10:
> - the terminal font default and row height → T23;
> - the tmux and pane-script changes (RGB colour, `COLORTERM`, blank rows before the agent) → T24, which owns
>   `sessions/terminal.rs`;
> - the "guessed" tooltip → T24, which adds the exact flag `Session.state_guessed`.
>
> T10 changes no Rust, no stored setting and no `seed.ts` default. It reuses T08's `PromptLine` as T08 ships it
> (segments split by "·"). Draft 2's icons are not adopted, so Chat, Terminal and New session share one line.
> Draft 2 shots: `Desktop/agent-console-files/screenshots/30-11/terminal-redesign/draft2/` (mock-1 running, mock-2
> needs you, mock-5 lost connection).

**Files:**
- `ui/src/features/terminal/TerminalView.tsx` and `terminal.css`. Touch `TerminalStack.tsx` only if the slot's flex
  needs it.
- `ui/src/features/sidebar/status.ts` (S-GL-7).
- Tests:
  - new `ui/src/features/terminal/TerminalView.look10.test.tsx`;
  - new `ui/src/features/sidebar/status.look10.test.tsx`;
  - the expected-only edits listed under Failing tests.
- Strings: `ui/src/i18n/settings/look10.{vi,en}.ts`, registered the way `look07` and `look16` are.

**Depends:** T08 (`PromptLine`) and T09 (the header and its needs-you text). M21-T03, T04a and T04b are merged.
- T23 may be open at the same time. It changes only the `fontFamily` line of `xtermOptions` and two expected values
  (see the file table).

**Not in this task:**
- What the NOTE above moves to T23 and T24.
- Case B, the user's own tmux (M23-T02).
- Click actions on host, folder and branch.
- The header state slot (T09).
- An ANSI-only Claude theme (rejected: Claude keeps its own colours).

**Interfaces (B5-2; draft 2):**
- **Frame**, top to bottom:
  1. the header, 48px (T09, unchanged here);
  2. the terminal;
  3. the line, 32px: T08's `PromptLine` inside `<div className="term-line">`, the last child of `.term`;
  4. the status bar.

  There is no `.term-exit` and no `.term-attention`: both CSS rules and every use of them go.
- **The line:**
  - `PromptLine` with `host`, `dir` and `branch`, from the same selector the Composer passes it (T08). Reuse it; do
    not write a second one.
  - `.term-line { flex: none; background: var(--background); border-top: 1px solid var(--border) }`. Drop the border
    if `PromptLine` already draws one.
  - When there is nothing to report, its right side holds the button `.term-line-find`:
    - ghost style, 24px high, with the magnifier `Icon` the title-bar search uses (12px);
    - the text `look10.find`, then the key cap "Ctrl+F" in the existing title-bar key-cap style (no new class or
      token);
    - `aria-label` = `terminal.findLabel`;
    - a click does what Ctrl+F does: it opens find, or focuses and selects its input.
  - `.term { container-type: inline-size }`. Under `@container (max-width: 720px)` the button shows only its icon.
- **One notice at a time, on the line's right side, in place of Tìm:**
  - Markup `<div className="term-line-note" role="status">`, plus `.bad` for an error (text in `--destructive-text`,
    no fill).
  - The text ends in an ellipsis; the buttons never shrink (`flex: none`).
  - Priority, highest first:
    ```ts
    type LineNotice = // local to TerminalView.tsx
      | { kind: "clear" }                                     // ub24.clearArmed + [ub24.clear: btn-destructive] [ub24.cancel]
      | { kind: "exit"; code: number | null; error: boolean } // StateGlyph fail|idle (12) + look10.exited / look10.exitedCode + [terminal.restart]
      | { kind: "reconnect" }                                 // StateGlyph idle (12) + ub24.reconnectIn {n} / ub24.reconnecting + [ub24.retryNow] [ub24.stopRetry]
      | { kind: "open"; problem: "not_running" | { title: string } } // rs04.notRunning | rs04.openFailed {title} (.bad) + [error.retry]
      | { kind: "input"; error: unknown }                     // rs03.inputFailed {title} (.bad), no button
      | { kind: "frozen" };                                   // ub23.frozenBanner, no button
    ```
  - The existing conditions decide which one shows: `clearArmed`, `showExit`, `reconnecting`, `shownProblem`,
    `inputError` and `session.watchdog_frozen`.
  - `exit.error` is `session.state === "error"`, which gives the ✕ glyph and `.bad`. Otherwise the glyph is the grey ○.
  - The main button keeps today's class (`btn btn-default btn-sm`); the other uses `btn btn-ghost btn-sm`. Both are
    24px high inside `.term-line-note`.
  - `ReconnectCard` becomes `ReconnectNotice` and keeps its countdown.
  - `RebootBanner` stays where it is (another task's file).
- **Terminal area:**
  - `.term-host { display: flex; flex-direction: column; justify-content: flex-end; margin: 12px 8px 4px 20px }`.
    Rows sit at the bottom, and the leftover part of a row goes above row 1.
  - The inline override keeps the user's padding; only the fallbacks change:
    `${py ?? 12}px ${px ?? 8}px ${py ?? 4}px ${px ?? 20}px`.
  - Focus mark:
    - `.term { border-top: 2px solid transparent }`;
    - `.term[data-kbd-focus] { border-top-color: var(--ring) }`;
    - `Highlight` under `@media (forced-colors: active)`.
  - `data-kbd-focus` is set while focus is inside the pane and the last input before that focus was a key.
    - A module-level `lastInput: "key" | "pointer"` is set by capture `keydown` and `pointerdown` listeners on
      `window`, registered once.
    - `resetters` sets it back to `"pointer"`.
- **xterm options** (`xtermOptions`):
  - `minimumContrast(s)` returns `s.min_contrast ?? 4.5` in both themes (today it is 3 in dark).
  - `cursorBlink: s.cursor_blink && !matchMedia("(prefers-reduced-motion: reduce)").matches`. The default stays
    `false`.
  - Unchanged: `--terminal-bg` and `--terminal-fg` in both themes, and Claude's own colours.
- **Lost connection** (`session.state === "disconnected"`):
  - `.term[data-offline] .term-host { opacity: 0.6 }`. The last screen stays.
  - On entering the state: `term.options.disableStdin = true`, and a local `term.write("\x1b[?25l")` that never goes
    through `ptyWrite`.
  - On leaving it: `disableStdin = false`. Do not write `?25h`: the reopen's redraw restores the program's own
    cursor state.
  - Copy still works.
- **Bell:**
  - `attention`, `setAttention`, the `turn_completed` listener (`offCompletion`) and the ring go.
  - `bell_notify` (the Windows notification) stays.
  - TerminalView no longer reads `attention_highlight`, and its stored value is kept. T23 removes its row from
    Settings › Terminal.
- **State colour** (`status.ts`; S-GL-7): `case "disconnected": return s.reconnect ? "idle" : "attention";`
  - `needsYou` follows by itself, so the counts, the title-bar pill and the ledger drop a session that is
    reconnecting by itself.

- [x] **Failing tests**
  - Kept, in `TerminalView.look10.test.tsx`:
    - `terminal_has_prompt_line_below` `// S-VI-5`:
      - the last child of `.term` is `.term-line`, with host, folder and branch, and Tìm + Ctrl+F on its right;
      - clicking Tìm opens find with the focus in its input.
    - `no_band_above_the_terminal` `// S-VI-9`: a running session with nothing to report has only `.term-host` and
      `.term-line` in `.term`, and no `.term-exit` anywhere.
    - `terminal_stays_dark_in_light_theme` `// S-VI-7`: a guard, already true at `terminal.css:13-14`. Record it as
      "green before" in the NOTE.
  - New, in `TerminalView.look10.test.tsx`:
    - `state_message_replaces_find` `// S-VI-5` `// S-UB-13`:
      - disconnected with `reconnect: { attempt: 2, next_in_s: 15 }` shows the countdown, Thử ngay and Dừng tự nối,
        and no Tìm;
      - back to `working`, Tìm returns.
    - `one_notice_at_a_time_in_priority_order` `// S-VI-5`: a table of pairs; the higher one shows.
    - `exit_is_said_in_the_line` `// S-TM-3`:
      - code 1 in state `error` gives ✕, "Đã thoát · mã 1" and `.bad`, and Khởi động lại restarts;
      - code `null` gives ○ and "Đã thoát".
    - `m21_notices_keep_their_buttons` `// S-VI-5`: rs04 + Thử lại, rs03, ub23, and ub24 + Xoá / Huỷ, each in
      `.term-line-note` with `role="status"`.
    - `offline_screen_dims_and_hides_cursor` `// S-UB-13`:
      - `data-offline`, `disableStdin === true` and a local `\x1b[?25l` write;
      - back to working, `disableStdin === false`.
    - `focus_mark_only_from_the_keyboard` `// S-VI-16`
    - `contrast_floor_is_4_5_in_both_themes` `// S-VI-16`: dark and light give 4.5; a user value of 7 is kept.
    - `text_inset_and_rows_at_the_bottom` `// S-VI-16`:
      - `terminal.css` holds the `.term-host` margin and flex rules above;
      - `padding_x: 10, padding_y: 6` gives the inline margin `6px 10px 6px 10px`.
    - `bell_never_draws_a_ring` `// S-VI-1`: replaces the two tests at `TerminalView.test.tsx` ~554–569 that expect
      `term-attention`. It keeps their `// S-…` tags and still checks `bell_notify`.
    - `reduced_motion_never_blinks` `// S-GL-9`
  - New, in `status.look10.test.tsx`:
    - `reconnecting_by_itself_is_grey` `// S-GL-7`:
      - with a plan: `idle`, and `needsYou` false;
      - without one: `attention`, and `needsYou` true.
  - Allowed expected-only edits:
    - the exit text in `TerminalView.test.tsx::exited_banner_and_restart` and in `::the banner speaks the interface
      language and leaves out a code that does not exist`;
    - the `disconnected` row of these tests, if they pin orange:
      - `ChatView.test.tsx::each state shows its label with the status colour`;
      - `SessionCard.test.tsx::every state gets its status look and a state label in the tooltip`;
      - `StateGlyph.test.tsx::card_header_pane_palette_queue_use_the_glyph`;
    - a dark contrast pin of 3, if one exists.
  - Every other M21 test stays green unchanged. No test selects `.term-exit`.
  - In the T10 commit, delete the `- S-VI-16:` line under "Accepted gaps" and drop `M20-T10` from the `- S-VI-5:` line
    there, then regenerate the table.
- [x] **Verify:**
  - `npm --prefix ui test -- src/features/terminal src/features/sidebar src/features/chat/ChatView src/ui/StateGlyph`
  - `node scripts/traceability.mjs`, then `node scripts/traceability.mjs --check`
  - `npm run check`. T10 is UI only, so its merge takes the fast gate.
  - Screenshots at 1440×900 and 960×600, in dark and light, in vi and en, next to draft 2's mock-1 and mock-5:
    - running;
    - reconnecting (grey and dimmed; `ipc/preview.ts:135`);
    - exited with code 1, and with code 0;
    - keyboard focus.
  - The NOTE records the rows × columns before and after at 1440×900.

**Benchmark:**
- Windows Terminal and VS Code's terminal state a process exit in one line and keep the screen.
- VS Code reconnects a remote by itself and shows it only in its status bar.
- tmux keeps one status line.
- Here: one header, the terminal and one line. A state never covers or tints the text, and a reconnect that needs
  nothing from the user is not orange.

### Task M20-T11 (R+U): file:line links in terminal output

> NOTE (30/11/2026; the user works in WSL): this text replaces the T11 of 26/11 and adds sessions on WSL, SSH and
> Docker hosts. They open through VS Code Remote, as the host panel's "Mở trong VS Code" does (M11, `open.rs:286-304`).

**Files:**
- Rust and Tauri: `crates/ac-core/src/open.rs`, `src-tauri/src/commands/system.rs`, `src-tauri/src/main.rs` (register
  the command).
- IPC: `ui/src/ipc/api.ts`, `ui/src/ipc/tauri.ts`, `ui/src/ipc/fake.ts`.
- Terminal: `ui/src/features/terminal/links.ts` (new) and `ui/src/features/terminal/TerminalView.tsx`.
- Their tests, and `crates/ac-core/tests/open_editor.rs` (the remote case with the stand-in `code.cmd`).

**Depends:** T10 and M21-T04b (`TerminalView.tsx`, `main.rs`, `ipc/*`). T23 shares `ipc/{api,tauri,fake}.ts` and
`main.rs`, so T11 waits while T23 is open.

**Flags:** the app opens a path taken from program output, so the CEO reviews this task. Nothing is executed.
- On this computer, the path must resolve inside the session's worktree or be an existing absolute file.
- On a WSL, SSH or Docker host, the core checks every call with the rules of `vscode_remote_uri` (S-VM-13): an
  enabled host, an absolute POSIX path under the host's work folder, and no `..`.

**Interfaces:**
- How it works today:
  - `open_remote_in_editor(host, path)` runs `code --folder-uri vscode-remote://<authority><encoded path>`.
  - The authority is `wsl+<distro>`, `ssh-remote+<alias>` or `attached-container+<hex>` (Docker, best effort).
  - Every check lives in `vscode_remote_uri` (`open.rs:236-284`).
  - `uri_path` encodes every character outside `A-Za-z0-9-._~`, `:` included (`open.rs:202-221`), so the `:line`
    suffix is added after the encoding.
```rust
/// Opens `path` at `line` (1-based) and `column` in VS Code (`code -g <path>:<line>[:<column>]`); same errors as
/// `open_in_editor` (VsCodeCliMissing, VsCodeOpenFailed, …).
pub fn open_in_editor_at(path: &Path, line: u32, column: Option<u32>) -> Result<()>;

/// The command line that opens `path` of `host` at `line` and `column` in VS Code Remote: the launcher of
/// `remote_editor_command` and exactly three arguments, `--goto`, `--file-uri` and
/// `<vscode_remote_uri(host, path)>:<line>[:<column>]`. The suffix is added after `uri_path` (which encodes `:`) and holds
/// digits only. Every refusal of `vscode_remote_uri` applies; nothing starts when it refuses.
pub fn remote_goto_command(host: &Host, path: &str, line: u32, column: Option<u32>) -> Result<(PathBuf, Vec<OsString>)>;

/// `remote_goto_command`, then the batch-length check and `run_editor`, as `open_remote_in_editor` does (same wait, same
/// messages).
pub fn open_remote_in_editor_at(host: &Host, path: &str, line: u32, column: Option<u32>) -> Result<()>;
```
- **IPC:** `openInEditorAt(hostId: string, path: string, line: number, column?: number): Promise<void>`.
  - The command `open_in_editor_at(host_id, path, line, column)` reads the host the way M11's "Mở trong VS Code"
    command does.
  - It calls `open_in_editor_at` for this computer, and `open_remote_in_editor_at` for WSL, SSH and Docker.
  - The FakeApi records the call.
- **`links.ts`:**
  `export function fileLinks(text: string, posix: boolean): { start: number; end: number; path: string; line: number; column?: number }[]`
  - It matches `path:line[:col]` and `path(line,col)` for relative paths.
  - Absolute paths:
    - with `posix` false (this computer): Windows absolute paths;
    - with `posix` true (a WSL, SSH or Docker session): POSIX absolute paths (`/home/u/w/src/a.ts:3`), and no Windows
      paths.
  - It never matches inside a URL (http(s) stays as S-TM-4 says) and never matches a time such as `12:30:45`.
- **Opening:**
  - Ctrl+click, as for URLs.
  - A relative path resolves against the session's worktree: as before on this computer, and joined with `/` on a
    remote host.
  - A refused remote path shows the existing VS Code Remote error. There is no new string.
  - Docker is best effort, as the host panel's VS Code is (`container_authority`).

- [x] **Failing tests** (`// S-VI-7`, `// S-TM-4`; the remote ones also `// S-VM-13`):
  - `finds_relative_and_absolute_file_lines` (a table);
  - `ignores_urls_and_times`;
  - `relative_path_resolves_in_worktree`;
  - `posix_paths_only_in_remote_sessions`;
  - `remote_relative_path_joins_worktree_with_slash`: a WSL session gives
    `openInEditorAt(<hostId>, '/home/u/w/src/a.ts', 3)`;
  - Rust `goto_args_name_line_and_column`: tests the argument builder; no process starts;
  - Rust `remote_goto_puts_line_after_the_encoded_path`, a table:
    - `vscode-remote://wsl+Ubuntu/home/u/w/src/a%20b.ts:42:7`;
    - `ssh-remote+box`;
    - no column gives `:42`;
  - Rust `remote_goto_refuses_what_vscode_remote_uri_refuses`: outside the work folder, `..`, a disabled host, this
    computer;
  - `open_editor.rs::open_remote_in_editor_at_runs_code_with_goto_file_uri`: the stand-in sees exactly the three
    arguments;
  - `fake_api_records_open_at` (with `hostId`).
- [x] **Verify:**
  - `cargo test -p ac-core --all-features open::`
  - `cargo test -p ac-core --all-features --test open_editor`
  - `npm --prefix ui test -- src/features/terminal src/ipc`
  - `npm run check`
  - Once before merge, with the user's OK to use their distro, the CEO Ctrl+clicks `src/…:N` in a WSL Claude session
    and checks that VS Code (WSL) opens at line N.
    - The `--goto --file-uri` form is believed from VS Code's CLI; no test starts VS Code.
    - If VS Code ignores the line, switch to `code --remote wsl+<distro> -g <path>:<line>` inside T11 and record it in
      the NOTE.

**Benchmark:**
- VS Code's integrated terminal and Windows Terminal open `file:line` on Ctrl+click, and so does VS Code's terminal
  inside a Remote-WSL window.
- Here agent output does the same from the Windows app, for this computer, WSL and SSH.

> VERIFIED NOTE (01/12/2026): CEO round 1 `work/ceo-phong-cach/m20-t11-review-r1.md` APPROVED product `d63018f4`, no required changes. Parser/provider/IPC and R1 UNC regressions observed RED before GREEN; Windows local disk prefix is checked before filesystem metadata, and the UI rejects UNC links. Final assigned focused run: 68 files/511 tests PASS (110.18s), typecheck 0, fmt 0, `cargo check -p agent-console --offline` 0; 18 `open::` tests and 2 stand-in-editor integration tests PASS. Headless FakeApi QA: 12 scenes, 24 personally viewed PNGs at 1440/1280/960, vi/en, dark/light; plain click 0 calls, Ctrl+click exact host/path/line/column, no JS errors or horizontal overflow. Notes and three self-review passes: `work/m21u/t11-review.md`, `t11-dev.md`; screenshots `01-12/M20/T11/round2`. Extra mock files `ui/src/test/setup.ts` and `ui/src/features/team/MeetingView.terminal.test.tsx` expose `registerLinkProvider` because they render the real TerminalView; T23 atlas/font changes are retained. Optional diagnostic-detail N1 is deferred; approved product remains unchanged. Interrupted Rust GREEN1 and failed first capture are excluded from proof. Accepted native gap (CEO R1): real VS Code WSL Ctrl+click moves to the user's first real-app run; no WSL/SSH/native app/real editor/IME/screen-reader test is claimed. If VS Code ignores the line, use `code --remote wsl+<distro> -g <path>:<line>` as the plan says. Docker remains best effort. Closure ticks record approval with this explicit gap; the full Rust/UI merge gate is pending and belongs to the CEO.

### Task M20-T12 (U+R): Split view

> VERIFIED NOTE (01/12/2026, CEO R2 APPROVED 16:22): product `a46d5720c8d54f12e4f592fe861edd7fc46f4054`, review `work/ceo-phong-cach/m20-t12-review-r2.md`, evidence `work/m21u/t12-review-r2.md`. Assertion RED preceded implementation: R2 UI 7 expected failures/58 pass and Rust charset row 1 expected failure; GREEN UI 7 files/110 pass and peek 21 pass. Full Rust workspace `--all-features --no-fail-fast --offline`: 81 result blocks, 2588 pass, 0 fail, 32 ignored, no warnings; unchanged db_steps 50 ms bound passed. Full Vitest: 314 files/3843 pass (245.00 s, 4 workers after fresh mem_ok 12 under USER speedup order); typecheck, fmt and diff check exit 0. All 20 round4-retry1 original images personally viewed: 1440x900/1280x720/960x600, vi/en, light/dark, plus loading/error at 960. Header centre spread 0; no JS errors, horizontal overflow, PTY open/resize or transcript paging; minimum measured pane width 378 px and 12 forced-colour outline probes passed. Failed round4 arbitrary 40 px header guard is excluded and preserved; CEO 16:02 approved the centre-alignment harness correction. Code, wording and UX self-reviews are in `work/m21u/t12-dev.md`. Extra compiler/caller paths: `crates/ac-core/src/team/wait.rs`, `ui/src/ipc/fake.ts`, `ui/src/ipc/fake.peek.test.ts`, `ui/src/features/needs/needs.test.ts`, `ui/src/app/App.startup.test.tsx`, `ui/src/spec.test.tsx`, `ui/src/windows.test.ts`; generated `SessionPeek.ts` came only from Rust export. Accepted gap: browser FakeApi evidence does not establish native PTY rendering, IME or screen-reader behaviour; no real app, agent CLI, WSL/SSH or real editor was run. Main `d2d85314` (T22 and T17 merged) integrated without conflicts at `fa4a5925`; closure docs restored from owned stash. Post-integration TRACE generator and check both exit 0: 323 requirements, 0 missing, 79 accepted gaps (16.49 s, CEO-authorized tiny slot). CEO full merge gate remains pending; lane verification is not a gate claim.

> NOTE (CEO R1, BOARD 01/12 13:48 and review `work/ceo-phong-cach/m20-t12-review-r1.md`): GAP is the 1 px line (D3), CEO R1. This supersedes GAP12 below: touching square cells use grid gap 0 and single 1px divider lines; `layout.ts` uses `GAP = 1` with the same formula and 340px minimum. Titles are plain text buttons with transparent border/fill and zero inline padding, retaining focus rings. Only the selected filter is boxed; other filters are transparent with hover fill. Key hints add localized action words for J/K, A, D, R and O; a split-container query hides words at 1100px or narrower. Optional N1 is accepted: consume ESC intermediate bytes before their final byte, covered by a charset-designation test row. Observe assertion RED before these fixes. Before R2, one CEO slot runs the full Rust workspace with `--all-features --no-fail-fast`, typecheck, full Vitest (2 workers), then round4 photos at 1440x900/1280x720/960x600 in vi/en light/dark plus loading/error. Full-suite verification is required because model.rs is shared. No main writes/push/self-merge/native app/WSL/SSH.

> NOTE (01/12/2026, CEO amendment `work/ceo-phong-cach/m20-t12-amendment.md`): T12 is now U+R. Add read-only `SessionPeek.last_turn_completed: Option<TranscriptItem>` (newest TurnCompleted unless a UserMessage is newer) and `terminal_tail: Vec<String>` (at most 3 nonblank lines, only Terminal/Blank shell sessions). `peek_from_items` sets the receipt and leaves the tail empty; `PtyManager::backlog_tail` copies a UTF-8-safe byte window without starting/resizing a PTY; `Core::session_peek` adds `screen_tail` from the last 8192 backlog bytes, and the Tauri command calls it. `screen_tail` strips CSI/OSC/BEL-or-ST/DCS/APC/PM/SOS/two-byte ESC, handles CRLF, bare CR and BS, drops other C0, trims trailing spaces, caps lines at 200 chars and returns the last requested nonblank lines. No VT parser or agent TUI tail. UI reuses TurnReceipt with zero command/file/diff counts; FakeApi seeds add both fields, a shell's three lines and a finished receipt. Additional files: `crates/ac-core/src/{model.rs,sessions/peek.rs,pty.rs,lib.rs}`, `src-tauri/src/commands/sessions.rs`, `ui/src/ipc/seed.ts`, generated-only `ui/src/bindings/SessionPeek.ts`, and compiler-named struct literals (list in final NOTE). Tests add `peek_keeps_the_last_finished_turn`, `screen_tail_strips_escapes_and_keeps_last_three`, `backlog_tail_is_read_only_and_char_safe`, `session_peek_tail_only_for_shell_terminals`; UI tail/receipt tests read the new fields. Verify adds `cargo test -p ac-core --all-features peek`, `screen_tail`, and `export_bindings`; CEO Rust gate, C >= 15 GiB. Never call transcript paging (marks read) or ptyOpen (starts/resizes) to populate a pane. Preparation started by CEO BOARD 01/12 11:37 while T11 gate runs; no machine job before gate END.
**Execution plan (M21U, CEO 01/12 11:37):**
1. Docs first: record the approved U+R interface and bounded scope here. Prepare failing tests only while the T11 exclusive gate runs; no dependency install, test, build, capture or Rust job until its END.
2. After the gate and literal T11 MERGED, integrate that main into this branch before verification. Write neutral stubs only for new named interfaces, observe assertion RED in assigned small UI/Rust slots, then implement the core receipt/read-only shell backlog tail and generated SessionPeek binding. Never hand-edit generated bindings.
3. Reuse StateGlyph, TurnReceipt and existing grid selection/permission/send/queue behaviour. Restyle header/panes/reply line, add width-aware columns with GAP12/min340; no new dependency or actual agent TUI tail. Register new vi/en keys in existing i18n pattern. Update FakeApi seeds and every SessionPeek literal named by the compiler; list extra paths in final NOTE/commit.
4. Run targeted RED/GREEN plus relevant existing grid/peek/backlog checks, typecheck/fmt/command compilation in CEO slots; full check is CEO gate only. FakeApi headless QA at1440/1280/960 vi/en light/dark, empty/loading/error/long text, receipt/shell/permission/reply/focus; personally view all PNGs and record code/wording/UX selfreviews before REVIEW. Keep read-only peek, no data loss or selection/send regressions.
5. CEO APPROVED -> docs closure/TRACE/READY; CEO merges. No push/selfmerge/main writes/native app/WSL/SSH/real editor. No unrelated cleanup or dependencies.

**Files:**
- `ui/src/features/grid/SplitView.tsx`, `GridPane.tsx`, `layout.ts` and `grid.css`.
- Their tests.
- New strings: `ui/src/i18n/settings/look12.{vi,en}.ts`.

**Depends:** T04 and T07.

**Interfaces (B4, B5-5, B5-6; Appendix C §9):**
- **Header:**
  - "Xem song song" with the count;
  - the filter pills of S-SV-2; the selected pill gets `--hover-fill` and a 1px `--ring`;
  - key hints on the right.
- **Panes (S-VI-11)** are cells divided by 1px `--border` lines, as in tmux.
  - The selected pane gets `--sidebar-accent`, an inset 1px `--ring` and a "›".
  - Line 1: the title (13/600) and mono meta (agent icon · project, plus the host when it is not this computer), as in B4.
  - Line 2: the glyph, the state and a mono time.
  - Then the block of what it needs:
    - a command in mono on `--code-surface`;
    - or an error with a red rule;
    - or the last message, clamped to 3 lines with S-GL-11 room.
  - A Terminal pane shows the last 3 terminal lines on `--terminal-bg`.
  - A finished turn shows the receipt line (T07).
  - Actions: Cho phép [A] / Từ chối [D].
- **Reply (amends S-SV-3):**
  - The selected pane shows the framed input.
  - The other panes show one dim line, "› Trả lời…". It becomes the input on click or focus.
  - Enter sends or queues as today.
- **`layout.ts`:**
  - `export const GAP = 12;` (the `gap` of `grid.css:17`; `layout.ts` has no such constant today).
  - `export function gridColumnsFor(n: number, width: number): number` returns `Math.min(gridColumns(n), Math.max(1, Math.floor((width + GAP) / (340 + GAP))))`.
  - A pane is never narrower than 340px (S-VI-9).

- [x] **Failing tests** (`// S-VI-11`, `// S-VI-9`, `// S-SV-3`):
  - `only_selected_pane_frames_the_reply`;
  - `reply_line_becomes_input_on_focus`;
  - `columns_never_under_340px` (a table of n × width);
  - `terminal_pane_shows_last_three_lines`;
  - `finished_pane_shows_receipt`.
- [x] **Verify:**
  - `npm --prefix ui test -- src/features/grid`
  - `npm run check`

**Benchmark:** tmux and Zellij panes, and VS Code editor groups. Here every pane can be answered without heavy frames.

---

### Task M20-T13 (U): New session dialog, palette, onboarding, confirm dialogs

> VERIFIED NOTE (01/12/2026): CEO round 1 `work/ceo-phong-cach/m20-t13-review-r1.md` requested N1–N4; round 2 `work/ceo-phong-cach/m20-t13-review-r2.md` APPROVED product `045c32bc`. Clean final focused run: 46/46 files, 511/511 tests PASS (72.82s), typecheck 0. Earlier full UI-only check at `ee8a7971`: 303/303 tracked files, 3753 tests PASS (188.97s), scripts 18 PASS, TRACE 323; final full check after review fixes belongs to the CEO UI gate, not claimed here. All 120 round-1 font-ready photos and 40 round-2 crops personally viewed; 1440/960, vi/en, light/dark, with round-1 forced-colour/mode-focus coverage. Round-2 chip contrast is at least 7.725:1; 0 JS errors, no horizontal overflow. RED, clean GREEN4, excluded overlapping runs and code/copy/UX self-reviews: `work/m20c/t13-dev.md`, `t13-review-r2.md`. Extra paths required by review: shared `ui/src/ui/primitives.css` fixes Create/Permission key chips once; `ui/src/i18n/vi.ts` and `en.ts` remove three unused delete keys; `ui/src/app/sessionKeys.test.tsx` follows dialog names with all safety/focus assertions retained. Worktree sessions say Delete session/Xoá phiên; folder sessions say Remove session/Gỡ phiên and preserve the folder. Native IME/screen-reader speech/real app/WSL/SSH/agent CLIs were not tested. No Rust or new dependency.

> NOTE (30/11/2026 caller integration): extra path `ui/src/app/sessionKeys.test.tsx` updates only three exact delete-button selectors after the required explicit action label becomes "Xoá phiên". The confirmation, pending-deletion and focus-restoration assertions remain; the exact task verification first failed at all three selectors. Other "Xoá" actions, including account removal, are unchanged.

> NOTE (CEO ruling 30/11/2026 20:39, BOARD): UI-only preview A. A git project shows the known worktree root plus `/…`, never a predicted slug or unique leaf. The existing Tooltip says `look13.whereHint` (vi: "Phiên có thư mục riêng trong {root}; tên thư mục được đặt khi tạo."; en: "The session gets its own folder in {root}; the folder is named when it is created."). Folder projects show their exact folder with no unknown leaf or explanatory tooltip. Branch comes from the current BranchPlan only while a name or branch is entered; stale plans never carry across host/field changes. No Rust change or automatic remote preflight. Local CLI versions come from AppInfo; remote versions stay explicitly unknown. Existing Modal confirmations and onboarding keep their behavior; the single-session delete action becomes "Xoá phiên" / "Delete session".

> NOTE (CEO visual QA 13:01, 28/11/2026): toolbar text actions are drawn without a box in the mock; decide here (dialog Back). T03 does not add a variant.

> NOTE (CEO review of M20-T01, 28/11): T01 writes key combos as Ctrl+X in the strings, and the chat empty state already shows `Ctrl+N` (`p4.empty.shortcut`). The create button's chip hard-codes `Ctrl Enter` (`CreateWorktreeDialog.tsx:407`). Write `Ctrl+Enter`.

**Files:**
- `ui/src/features/create/CreateWorktreeDialog.tsx` and `create.css`.
- `ui/src/features/palette/Palette.tsx` and `palette.css`.
- `ui/src/features/onboarding/OnboardingDialog.tsx`.
- `ui/src/features/sidebar/DeleteSessionDialog.tsx` and `SleepConfirm.tsx`.
- `ui/src/app/QuitConfirm.tsx`.
- Their tests.
- New strings: `ui/src/i18n/settings/look13.{vi,en}.ts`.

**Depends:** T04 and T08 (`PromptLine`).

**Interfaces:**
- **New session** (title "Phiên mới" from T01):
  - "Dạng phiên" is a segmented control: Chat | Terminal.
  - Each agent row shows the CLI version.
  - A `PromptLine` preview at the bottom shows where the session will live, such as "Máy này · agent-console-wt/fix-login · fix/login". It updates as the fields change.
- **Palette:**
  - rows 32px;
  - the selected option gets "›" and a fill;
  - section labels in mono;
  - session rows show the `StateGlyph`;
  - shortcut keys as `.kbd` on the right.
- **Onboarding and confirm dialogs** use the T03 primitives. A destructive confirm button names the action ("Xoá phiên", "Dừng cả nhóm"), never "Có" / "Không".

- [x] **Failing tests** (`// S-VI-4`, `// S-VI-5`, `// S-VI-8`):
  - `create_shows_where_the_session_lives`;
  - `create_mode_is_chat_or_terminal`;
  - `palette_marks_selected_option`;
  - `confirm_buttons_name_the_action`.
- [x] **Verify:**
  - `npm --prefix ui test -- src/features/create src/features/palette src/features/onboarding src/features/sidebar src/app`
  - `npm run check`

**Benchmark:** Linear's create dialog states where the new item goes, and Raycast and VS Code set the bar for palettes.

---

### Task M20-T14 (U): Settings: five groups, rows in the right place

> NOTE (CEO review round 1, 28/11/2026 17:46): extra scope `ui/src/i18n/settings/w0.{vi,en}.ts`, only `settings.pane.general.description` and `settings.pane.appearance.description`, corrects descriptions after Language moves to General. Update the existing keys in place to avoid leaving dead keys; four rendered pane/language assertions in SettingsPage.test.tsx fail on c86165aa before the copy fix. All other layout, groups, moved rows and focus evidence from the 380-image review is approved.

> NOTE (CEO scope approvals, 28/11/2026 14:29 and 17:20): three extra paths are required by the row moves and group ids: `panes/source-control/contrib.tsx` removes the ledger-model row/search entry and exports its unchanged global writer for Projects; `panes/appearance/Appearance.tray.test.tsx` keeps its existing assertions and row id, rendering/searching General; `W0.test.tsx` changes only the injected pane's group token from `interface` to `app`. The model remains global `source_control.ledger_model`, says it applies to every project in both languages, and is tested by writing on one project and reading on another. No project-config reinterpretation or deep-link id change.

> NOTE (CEO scope approval, 28/11/2026 17:30): the T14 Interfaces group table and moved-Language row also require three test updates: `W0.test.tsx:116` selects the search combobox by its accessible name, keeping every Escape/focus assertion; `panes/chat/chat.test.tsx:95-101` expects Agents after Accounts rather than Interface after Appearance and renames the test to match, keeping every bilingual/row assertion; `panes/quick-commands/QuickCommands.test.tsx:167` changes only the expected group from `workflows` to `agents`. No product, style or threshold changes in these files.

> NOTE (CEO visual QA 13:01, 28/11/2026): toolbar text actions are drawn without a box in the mock; decide here (Back to app). T03 does not add a variant.

> NOTE (CEO review of M20-T01, 28/11): T01 writes key combos as Ctrl+X in the strings, and the chat empty state already shows `Ctrl+N` (`p4.empty.shortcut`). The UI scale hint hard-codes `Ctrl =`, `Ctrl -` and `Ctrl 0` (`panes/appearance/index.tsx:50`). Write `Ctrl+=`, `Ctrl+-` and `Ctrl+0`.

**Files:**
- Settings shell (`ui/src/features/settings/`): `registry.ts`, `SettingsNav.tsx`, `SettingsPage.tsx`, `filter.ts`, `settings.css`.
- Panes: `ui/src/features/settings/panes/*/index.tsx` (group, order and title only), and the rows that move in `panes/general`, `panes/appearance`, `panes/git` and `panes/projects`.
- The tests that pin a pane: `panes/appearance/Appearance.test.tsx` and `SettingsPage.test.tsx`.
- New strings: `ui/src/i18n/settings/look14.{vi,en}.ts`.

**Depends:** T01 and T03. Rebase on M21-T04b if it adds its scrollback row to Settings › Terminal first.

**Interfaces (S-VI-12):**
- `SETTINGS_GROUPS = ["start", "app", "agents", "git", "machines", "about", "repositories"] as const`. "start" and "about" have no heading.
- Each pane's group:

| Group | Panes |
|---|---|
| start | setup-guide |
| app | general, appearance, notifications, shortcuts |
| agents | agents, accounts, chat, terminal, quick-commands |
| git | git (with the source-control contribution), cleanup |
| machines | hosts, session-search, stats, advanced |
| about | about |
| repositories | projects (one pane per project) |

- **Titles:**
  - chat "Trò chuyện" → "Chat";
  - session-search → "Lịch sử và tìm kiếm";
  - advanced → "Dữ liệu và mạng", and its "Cơ sở dữ liệu" row → "Dữ liệu của ứng dụng";
  - hosts → "Máy".
  - No group or section repeats the title of its pane.
- **Moved rows**, each keeping the same storage block and key:
  - "Ngôn ngữ" and "Khay hệ thống" → Chung;
  - "Hiện tệp bị Git bỏ qua" → Git;
  - "Model soạn sổ công việc" → Dự án.
- **Shell:**
  - the selected nav item gets "›" and a fill;
  - group labels use `.section-label`;
  - everything else stays as today, restyled by T02 and T03.
- **Deep links keep their ids:**
  - New session → agents;
  - UsagePopover and onboarding → accounts;
  - WorkspacesHeader → hosts;
  - chat → `agents.claude.mode`;
  - setup-guide → notifications / `repo-*`.

- [x] **Failing tests** (`// S-VI-12`, `// S-SE-1`):
  - `nav_has_five_groups_in_order`;
  - `no_heading_repeats_its_pane_title`;
  - `moved_rows_keep_their_stored_value`;
  - `search_finds_moved_rows_on_their_new_pane`;
  - `deep_links_still_open_their_rows`.
- [x] **Verify:**
  - `npm --prefix ui test -- src/features/settings`
  - `npm run check`

**Benchmark:** the settings of Linear and Raycast (few groups, short pages) and VS Code's grouped tree.

---

### Task M20-T15 (U): Settings › Agent: one card per CLI

> NOTE (CEO scope rulings, 30/11/2026 09:21, 09:42 and 09:44): option A reuses the existing rows and search entries exported from `panes/terminal/contrib.tsx`, `panes/source-control/contrib.tsx` and `panes/projects/contrib.tsx`, dropping only their Agents-pane registrations (Git and other registrations unchanged). No SettingsPage, registry or filter API change; keep every id, deep link, error text, env parser and latest-block merge. Exactly one `agents_launch` writer and queue serves both CLI cards and `trust_workspace`; regression `launch_writes_from_both_cards_do_not_overwrite` covers slow overlapping writes. `panes/terminal/TerminalSettings.test.tsx` gets locator/heading updates only, retaining every behaviour assertion. Two extra locators in `SettingsPage.test.tsx` change: :295 uses the CLI-qualified Path name, :299 scopes Detect again to the Claude card with `within()`; all settingsSet and healthCheck assertions stay. All four controls in both cards are tested for Label in Name in vi and en. Name these extra paths and reasons in the commit.

> NOTE (CEO wording ruling, 30/11/2026 09:46): D5's permission-mode wording gives way to `GLOSSARY.md`. Use "Chế độ quyền" / "Permission mode" in both cards and keep the CLI-qualified accessible mode names. The glossary and its i18n guard do not change.

> NOTE (CEO review r1, 30/11/2026 10:07; scope 10:14): each CLI card also owns its existing model/effort rows, after permission mode. `projects/contrib.tsx` exports ModelRows and SessionRows keeps only the shared resume/idle controls. Short visible labels have CLI-qualified accessible names; `projects/g2.test.tsx` changes only the two effort locators (former :70/:197), retaining every behaviour assertion. The header shows the version number (suffix retained), with raw CLI output in its tooltip, and a content-sized Detect button. Default paths use the full control width; custom paths show Reset beside a shorter field. Height means `.settings-content.scrollHeight` at 1440×900, default installed state, including the usual 96px bottom space, in vi and en. Baseline e55d8db9: vi2116/en2068; round1 vi1444/en1396. In-card look15 descriptions may omit repeated CLI names; search-entry copy stays unchanged. The pre-existing invalid-env draft loss is a separate follow-up after T15, before T16.

> NOTE (CEO scope ruling, 30/11/2026 10:28): `SettingsConsistency.test.tsx` updates only the former right-aligned-version assertion (:65) and its test title to the approved compact header contract: installation flex1/min-width0 and a bounded, ellipsized version. The shortcut-column assertion (:64) and every other test stay unchanged.

> NOTE (CEO review r2, 30/11/2026 10:43): remove the sidebar monogram class `mono` from versions; use the scoped version box with `var(--font-mono)`, muted colour and normal weight. Browser proof checks unclipped ordinary versions (scrollWidth<=clientWidth), bounded long-version ellipsis/raw tooltip and computed font/colour at both sizes/languages. A failed card probe shows the unchanged alert immediately after that card's header; a failed initial probe shows one alert above both cards. `detect_error_shows_in_the_card_that_asked` covers ownership, movement and retry; initial failure stays neutral. Round2 measured default scrollHeight vi/en1396; round3 rechecks it.

> VERIFIED (CEO round 3 APPROVED, 30/11/2026 11:06, `450befa7`): all 20 images reviewed by M20B; ordinary versions 37px unclipped, JetBrains Mono 12/400 muted, long version bounded at 160px with raw tooltip. Initial error appears once above both cards; explicit errors appear under the requested header and retry clears them. Default 1440×900 scrollHeight 1396 in vi/en, no sideways overflow or page errors. Focused 52 and final UI-only check 292 files/3648 tests, scripts 18, TRACE 319 and typecheck PASS; Rust unchanged and skipped under the approved UI-only gate. Bottom-edge alert visibility, shared error-icon alignment and forced-colour select chevrons are deferred to T21 by CEO. Invalid-env draft retention is the approved separate TextRow follow-up after T15 merge, before T16.

> NOTE (T15b follow-up, CEO ruling 30/11/2026 10:43, branch `m20/t15b-env-draft` after T15 merge): shared `terminal/fields.tsx` TextRow keeps typed text after any refused validation or IPC save, for every caller; persisted settings and inline errors remain unchanged until a successful retry. Remove the shared draft reset and correct its comment, with no env-only flag or parser/queue change. `TerminalSettings.test.tsx` covers invalid env retention and correction in both CLI cards, IPC refusal/retry, and the explicitly approved proxy expectation change to retain the rejected draft while leaving its saved value unchanged (including the existing URL/bypass length-error cases in vi/en, with localization and retry assertions retained). NumberInput rollback stays unchanged.

> VERIFIED (T15b, CEO APPROVED 30/11/2026 11:41, `3c4978c4`): isolated focused run 81 PASS; UI-only check 293 files/3664 tests, scripts 18, TRACE 319 and typecheck PASS. All 14 browser images reviewed by M20B (light vi 1440, dark en 960): invalid env and IPC-refused drafts remain with inline errors and unchanged saved blocks; correction and same-draft Enter retry save and clear the corresponding error; refused proxy text remains and correction saves. No page errors or sideways overflow. Existing label alignment against a control plus its error is deferred to T21 by CEO. No Rust or IPC changes; no native IME/screen-reader claim.

> NOTE (T15c follow-up, CEO ruling 30/11/2026 15:03, branch `m20/t15c-textrow-focus` from MERGED `a03b1483`): TextRow's own pending save must use readOnly and aria-busy while preserving focus; disabled remains controlled by the caller. Keep the pending commit guard, T15b draft retention, env parser, shared agents_launch writer/queue and NumberInput behaviour. Held-IPC env/proxy regressions must prove pending fields stay focused and cannot be edited, refusal preserves draft and saved settings, and Enter retries without refocusing. Existing network wholesale/null-clear and both-card writer assertions remain. CEO 16:59 permits reading/editing only today: tests are prepared but UNRUN, product code stays unchanged until an actual expected RED; no completion or verification claim.

> VERIFIED (T15c, CEO APPROVED 30/11/2026 20:15, `4b237b0e`, MERGED `6934ee81`): RED 2 expected FAIL; focused 82 PASS; UI-only check 295 files / 3708 tests, scripts 18, TRACE 319, typecheck PASS (lane and merge gate). CEO browser QA, 4 runs (1440 light vi, 1440 dark en, 960 dark vi, 960 light en), 32 images in `Desktop/agent-console-files/screenshots/30-11/M20/T15c/ceo/`: while a save is held (`?scenario=slow`) the Claude and Codex environment boxes and the proxy URL stay focused, read-only and busy, not disabled or dimmed; typing is ignored; a refusal keeps the draft and the focus; Enter retries; 0 page errors. Review: `work/ceo-phong-cach/m20-t15c-review-r1.md` (dossier).

**Files:**
- `ui/src/features/settings/panes/agents/index.tsx`, `StartModeField.tsx`, `agents.css` and `AgentsSection.test.tsx`.
- The headings and order of the contributions in `panes/projects/contrib.tsx`, `panes/source-control/contrib.tsx` and `panes/terminal/contrib.tsx`.
- New strings: `ui/src/i18n/settings/look15.{vi,en}.ts`.

**Depends:** T14.

**Interfaces:**
- **One card per CLI (Claude Code, Codex):**
  - The header shows the name, the version and "✓ Đã cài" with "Dò lại", or "Chưa cài" with "Dò lại". This replaces the "Đã cài đặt" group.
  - Rows, the ones the pane has today, regrouped (no new setting):
    - "Chế độ quyền" (CLI-qualified accessible names still identify Claude Code / Codex);
    - "Model mặc định" and "Mức suy luận" when the model supports it or an effort is saved (CLI-qualified accessible names);
    - "Đường dẫn" (today "Đường dẫn Claude" / "Đường dẫn Codex");
    - "Tham số" (today "Tham số Claude" / "Tham số Codex");
    - "Biến môi trường" (today "Biến môi trường Claude" / "Biến môi trường Codex").
- **Then one group, "Mọi agent":**
  - "Mở agent dưới dạng" (Chat / Terminal);
  - "Agent mặc định";
  - "Giữ máy tính thức";
  - "Tự đặt tên phiên từ tin nhắn đầu";
  - "Tin cậy thư mục làm việc";
  - "Tiếp tục phiên đang chạy sau khi khởi động lại";
  - "Cho phiên không hoạt động ngủ sau".
- Reference: `docs/design/identity/D5-cai-dat-agent.png`.
- **No single-row group titled like its row.** "Đặt lại" shows only when the value differs from the default.
- **Height:** `.settings-content.scrollHeight` at most 1,400px at 1440×900, default state, in vi and en (including 96px bottom space). Baseline e55d8db9: vi2,116/en2,068px.

- [x] **Failing tests** (`// S-VI-12`):
  - `one_card_per_cli_in_order`;
  - `reset_hidden_when_default`;
  - `no_single_row_group_named_like_its_row`;
  - `deep_link_agents_claude_mode_still_lands`.
  - `card_header_shows_version_number` (raw version tooltip and suffix);
  - `launch_writes_from_both_cards_do_not_overwrite`;
  - `every_cli_control_name_contains_its_visible_label` (vi and en, including model and effort).
- [x] **Verify:**
  - `npm --prefix ui test -- src/features/settings/panes/agents`
  - `npm run check`

**Benchmark:** Zed and Cursor give one block per provider.

---

### Task M20-T16 (U): Settings › Phím tắt as a table

> NOTE (CEO review of M20-T01, 28/11): T01 writes key combos as Ctrl+X in the strings, and the chat empty state already shows `Ctrl+N` (`p4.empty.shortcut`). `settings/shortcuts.ts` stores combos with spaces (`Ctrl Shift G`). The Phím column shows them as `Ctrl+Shift+G`.

> NOTE (M20B, 30/11): One table retains all 19 stable row anchors and all nine editable numbered-session slots. Chips and the live settings-search hint share plus separators and arrow glyphs; filtering accepts canonical chords and the displayed glyphs. Row actions remain in keyboard order while hidden until hover/focus; recording keeps them visible. Fixed composer keys retain their full explanation in a focusable tooltip. Persistence, validation, terminal priority, file actions and reload focus are unchanged. Isolated RED: 8 expected failures and 75 passing regressions; focused GREEN: all 83 pass. Full UI check: 293 files / 3,672 tests pass in 221.01s, plus typecheck, 18 script tests and all 319 traceability requirements. W0 and SettingsConsistency expectations follow the changed shared hint/table layout without removing behavior checks. CEO image/height review is pending.

> NOTE (CEO review r1, 30/11/2026 15:13): the first candidate measured 1,314px in vi and 1,306px in en at 1440×900, above the 1,300px limit. Default numbered-session keys now use one `Alt+1 … Alt+9` group; Edit opens the nine slots, Escape or leaving the row closes them, and modified slots remain fully shown. Add is a row icon; Remove appears on hover/focus without shifting the keys. Column/group labels use `.section-label`, the actions header is visually hidden, and hovered/focused rows use `--hover-fill`. Fixed/modified/disabled markers follow the keys, and paths wrap only after separators. The unused heading keys in `settings/k.{vi,en}.ts` are removed under the CEO's explicit item 6. The pending-save disabled-button blur could arrive after the promise settled and collapse the numbered editor; ignoring that specific blur retains refusal/retry while real row departure still closes it. Focused Windows/shortcuts checks pass all 98 tests. Fresh UI-only check: 293 files / 3,676 tests pass in 230.62s, plus typecheck, 18 script tests and all 319 traceability requirements. The first R2 full run failed the Windows clipping guard (fixed with overflow-x: clip and min-width: 0); its failed log is retained. CEO browser height/visual review is pending.

> NOTE (CEO review r2, 30/11/2026 16:16): browser heights now pass at 1,278px (vi) and 1,270px (en), default 1440×900; all 42 round-two images were reviewed by M20B. The remaining Escape bug came from the Settings capture listener closing before the unarmed slot editor handled the key. SettingsPage now respects the existing `isLocalEscape` contract; the expanded row owns Escape, folds, and focuses Edit. A second Escape leaves Settings. Four new `alt_slots_escape_keeps_settings` cases (vi/en, Edit/unarmed-slot focus) failed with view=chat before the fix; all 102 Windows/shortcuts tests pass after it. Per CEO, the previous full UI result is carried and the merge gate supplies final full proof; the browser Escape probe is pending.

> VERIFIED (M20B, CEO APPROVED r3 30/11/2026 16:28, `4d4aa8ad`): all 19 row anchors, compact default Alt range, nine independently editable slots, hover/focus actions, key filtering, file actions, pending/refusal/retry and terminal priority retained. Windows + shortcuts: 102 PASS after four expected Escape failures; pre-Escape full UI: 293 files / 3,676 PASS, typecheck, 18 script tests and TRACE 319, carried by CEO. All 42 round-two images viewed; browser heights 1,278px vi / 1,270px en at 1440×900. CEO round-three probe confirms first Escape folds and focuses Edit while Settings stays, second Escape leaves, and leaving the row folds. Verified main `0d180ff9` merged into the task branch before READY. Final full UI proof belongs to the CEO merge gate. No Rust/IPC change; browser/FakeApi evidence does not prove native IME, real CLI or screen-reader behavior.

**Files:**
- `ui/src/features/settings/panes/shortcuts/index.tsx`, `actions.ts`, `shortcuts.css` and `shortcuts.test.tsx`.
- New strings: `ui/src/i18n/settings/look16.{vi,en}.ts`.

**Depends:** T15. The terminal's keys come from M21-T09 and T09b (plain keys and Ctrl+B stay in the terminal); the
table shows them as the terminal's, with the strings of `settings/k.{vi,en}.ts`.

**Interfaces:**
- **A table:** Lệnh | Phím | actions.
  - The actions "Sửa", "Về mặc định" and "Bỏ phím" appear on row hover and on focus.
  - The keyboard reaches all of them.
- **Alt+1…9 is one row:** "Mở phiên thứ 1–9".
- **The extra heading goes:** "Phím tắt bàn phím".
- **The filter box** matches a command or a key.
- **Height:** at most 1,300px at 1440 wide. It was over 2,400px.

- [x] **Failing tests** (`// S-VI-12`):
  - `shortcuts_render_as_table`;
  - `row_actions_on_hover_and_focus`;
  - `alt_digits_are_one_row`;
  - `filter_by_key`;
  - `alt_digits_compact_at_rest`;
  - `alt_digit_slot_edits_alone`;
  - `alt_slots_escape_keeps_settings`.
- [x] **Verify:**
  - `npm --prefix ui test -- src/features/settings/panes/shortcuts`
  - `npm run check`

**Benchmark:** VS Code's Keyboard Shortcuts editor: a table, search by key, actions on hover.

---

### Task M20-T23 (U+R): Font picker with Vietnamese first

> VERIFIED NOTE (01/12, CEO reviews and probes accepted 09:23): `work/ceo-phong-cach/m20-t23-review-r1.md` and `m20-t23-review-r2.md` reviewed the Rust and UI. Product `e3091841` fixes popup heading/scrollbar clicks saving unfinished text: observed RED saving `o`, then fonts GREEN 2 files/24 tests and CEO real 8 px scrollbar probes PASS (track and thumb scroll, draft/focus/list retained without saving; option selection still saves). Main `150beb07` is integrated by merge `084802e2`, keeping T10 reduced-motion cursor/minimum contrast 4.5 and T23 fontStack. Its new T10 fixture needed `clearTextureAtlas` (`a82294d5`): first integrated run exposed 19 unhandled rejections; clean rerun passed 108 files/1215 tests in 129.49 s with no errors, plus typecheck and TRACE check. Lane B personally viewed all 41 round-1 and all 145 round-2 PNGs; round-2 report has 0 failures, all popup/switch/error hit-tests true, eight actual terminal rows at 20 px and 48 JetBrains Mono previews at 20 px. Windows GDI fonts test passed before N1; CEO reruns it and the full Rust/UI merge gate after READY. S-VI-17/S-VI-18 requirement-level Accepted gaps are removed and TRACE regenerated. Accepted native gap: the user checks Lucida Console with `Ẫỗữặ` falling back to JetBrains Mono at the next build (CEO 30/11 21:17); no native app, IME or screen-reader QA is claimed. Typed symbol names remain accepted with the not-installed hint. Closure ticks record approval with these explicit gaps; the CEO merge gate remains pending.

> NOTE (CEO round 1, 01/12 08:46): omit GDI `SYMBOL_CHARSET` entries, which map letters to pictures; another text-charset entry for the same family remains eligible. The fake proportional missing-marks family is Impact instead of Wingdings. Typed symbol names remain accepted with the not-installed hint (accepted gap). FontPicker uses a fixed body portal positioned against the entire field block, including its wrapped Show all switch and list error; placement follows Menu without changing Menu or settings.css. Terminal previews remeasure after the selected font loads. Round 2 capture adds hit-testing assertions and repeats every scene in all eight variants.

> NOTE (copy, 30/11): `look23.bundled` uses “Đi kèm ứng dụng”. CEO's 30/11 09:46 ruling establishes that words come from GLOSSARY.md (AGENTS.md, SPEC S-VI-8); its app → ứng dụng rule takes precedence over the old table wording. The existing glossary guard stays unchanged. Full check 1 exposed this one assertion failure before the correction; fresh validation follows.

> NOTE (CEO QA boundary, 30/11 21:17): no native app is opened, because tauri dev would use the user's real data. Real Windows GDI is verified by the native cargo fonts test; browser QA is run by the CEO in Edge. The in-app Lucida Console / Ẫỗữặ fallback check is an accepted gap for the user at the next build. This does not claim native IME or screen-reader testing.
> NOTE (T23 reach, 30/11): the conditional atlas refresh needs test-only `clearTextureAtlas` mocks in `ui/src/test/setup.ts`, `features/terminal/TerminalView.{input,tmux,flow,recover,find,gpu}.test.tsx` and `features/team/MeetingView.terminal.test.tsx` (eight files; original assertions retained). `TerminalSettings.test.tsx` verifies only the removed attention row. The Appearance input fixture clears the new visible Geist default before typing; its existing save assertions remain. FontPicker additionally tests keyboard visibility and committing a draft after focus passes through Show all.

> NOTE (step 1, 30/11 20:40, before any test): spike completed in 14 minutes. CEO report work/ceo-phong-cach/t23-spike.md; lane B notes work/m20b/t23-spike.md. GDI prototype: 212 families, all seven checked names match CSS; Lucida Console lacks Vietnamese letters. DOM and WebGL at DPR 1 give 17/19/20/21px for line height 1.0/1.15/1.2/1.25: DEFAULT_LINE_HEIGHT = 1.2. Scaling 125% gives 20.8px and 150% gives 20.65px at 1.2 (accepted; no DPR parameter). Cold WebGL keeps fallback glyphs after the bundled subset loads: CEO 20:38 requires preloadBundledFonts plus clearTextureAtlas after loading, guarded against disposal, and terminal_redraws_after_bundled_font_loads. All seven spike images personally viewed. Actual Rust installed_fonts test and native-app verification remain pending.


> Asked by the user on 30/11/2026: "thêm chức năng đổi font chữ nữa nhé, nhớ ưu tiên có apply cho Tiếng Việt được".
> Lane B, after T15c.
>
> CEO rulings, 30/11/2026:
> - The Vietnamese set is 134 letters: 67 lower case and 67 upper case, precomposed.
> - Weight families that GDI lists (for example "Cascadia Code SemiBold") fold into their family. A full name can
>   still be typed.
> - The app font keeps "" for Geist. The terminal font stores its name.

**Files:**
- Core:
  - new `crates/ac-core/src/fonts.rs`;
  - `crates/ac-core/src/lib.rs` (`pub mod fonts;`);
  - `crates/ac-core/src/settings_blocks/terminal.rs`;
  - `crates/ac-core/src/settings.rs` (one call, see Interfaces);
  - `crates/ac-core/src/diagnostics.rs`, only if its terminal field list must name the new field.
- App:
  - new `src-tauri/src/fonts.rs`: Win32, gated like `clipboard.rs` (ARCHITECTURE:35 allows Win32 there);
  - `src-tauri/src/commands/system.rs`;
  - `src-tauri/src/main.rs` (one registration line).
- Generated: `ui/src/bindings/FontInfo.ts` and `ui/src/bindings/TerminalSettings.ts`.
- UI:
  - new `ui/src/features/fonts/`: `fontStack.ts`, `FontPicker.tsx`, `fonts.css`, `fontStack.test.ts` and
    `FontPicker.test.tsx`;
  - `ui/src/ipc/{api,tauri,fake,seed}.ts`, plus new `ui/src/ipc/fake.fonts.test.ts` and `ui/src/ipc/tauri.t23.test.ts`;
  - `features/settings/panes/terminal/{index.tsx,rows.ts}`;
  - `features/settings/panes/appearance/{index.tsx,effects.ts,Appearance.test.tsx}`;
  - `features/terminal/TerminalView.tsx`: the `fontFamily` line of `xtermOptions` only. `TerminalView.test.tsx`:
    expected values only;
  - `features/hosts/HostTerminal.tsx` (line 40 only).
- Strings: `ui/src/i18n/settings/look23.{vi,en}.ts`.
- Docs: one `docs/design/GLOSSARY.md` row (font → phông chữ, short form: phông).

**Depends:** T15c.
- T10 may be open at the same time. T23 changes only the `fontFamily` line of `xtermOptions` and the expected values
  at `TerminalView.test.tsx:161` and `:341`. Whichever of the two merges second first merges main into its branch
  and keeps both changes.
- T11 shares `ui/src/ipc/{api,tauri,fake}.ts` and `src-tauri/src/main.rs`, so T11 waits while T23 is open.

**Flags:** the CEO reviews the Rust diff. This task has:
- a one-time upgrade of a stored setting (not a DB migration);
- one new IPC command;
- unsafe Win32 code.

**Interfaces:**
- **Step 1, spike.** Write it as a NOTE before any test, in at most 1 hour.
  - (a) Row height.
    - Use Edge headless on the fake UI at DPR 1, 1440×900, JetBrains Mono 13px.
    - Measure `.xterm-screen` height ÷ `term.rows` at line height 1.15, 1.2 and 1.25.
    - `DEFAULT_LINE_HEIGHT` is the smallest value that gives exactly 20.
    - Expected: 1.2. xterm's cell is floor(ceil(ascent+descent) × lineHeight), and 13.26 + 3.9 rounds to 13 + 4 = 17,
      so floor(17 × 1.2) = 20. If the char height is 18, the answer is 1.15.
    - Also record 125 % and 150 % scaling; those need not give 20.
  - (b) The list.
    - Run `installed_fonts()` once. Record the count and the entries for Consolas, Lucida Console, Cascadia Mono,
      Segoe UI and Arial.
    - In the WebView, check that three listed names render: the canvas width of "WMil" differs from plain `monospace`.
    - If GDI names do not work as CSS names, write `> BLOCKED:` with the evidence. The fallback for the CEO to choose
      is no Rust command: the picker offers a fixed list of common fonts, filtered by a canvas check.
      - installed: the width of "WMil" differs under two generic fallbacks;
      - Vietnamese: every letter has the same width under both;
      - monospace: "iiii" and "WWWW" have the same width.
  - (c) Cold start.
    - Use a new WebView profile, open a terminal and print "Ẫ ỗ ữ ặ". The marks must be in JetBrains Mono.
    - `preloadBundledFonts` below is the fix.
    - If the marks still come from the fallback, also call `term.clearTextureAtlas()` in `TerminalView.tsx` after the
      preload resolves, with the test `terminal_redraws_after_bundled_font_loads`.
- **Core, `fonts.rs`:**
  ```rust
  #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
  #[ts(export)]
  pub struct FontInfo {
      /// Family name as Windows lists it; used as the CSS family name.
      pub family: String,
      pub monospace: bool,
      /// Has every letter of VIETNAMESE_LETTERS.
      pub vietnamese: bool,
  }
  /// The 134 precomposed (NFC) Vietnamese letters: 67 lower case, then 67 upper case.
  pub const VIETNAMESE_LETTERS: &str = "àáảãạăằắẳẵặâầấẩẫậđèéẻẽẹêềếểễệìíỉĩịòóỏõọôồốổỗộơờớởỡợùúủũụưừứửữựỳýỷỹỵ\
  ÀÁẢÃẠĂẰẮẲẴẶÂẦẤẨẪẬĐÈÉẺẼẸÊỀẾỂỄỆÌÍỈĨỊÒÓỎÕỌÔỒỐỔỖỘƠỜỚỞỠỢÙÚỦŨỤƯỪỨỬỮỰỲÝỶỸỴ";
  /// `ranges` = (first code point, count), as GDI's GLYPHSET gives them.
  pub fn covers_vietnamese(ranges: &[(u32, u32)]) -> bool;
  /// Drops names starting with '@'; drops case-insensitive duplicates (first wins); drops "<F> <W>" when "<F>" is
  /// listed and <W> is in STYLE_WORDS; sorts by family, case-insensitive.
  pub fn tidy_font_list(fonts: Vec<FontInfo>) -> Vec<FontInfo>;
  const STYLE_WORDS: [&str; 13] = ["Thin", "ExtraLight", "Light", "SemiLight", "Regular", "Medium", "SemiBold",
      "Semibold", "Bold", "ExtraBold", "Black", "Heavy", "Condensed"];
  ```
- **App, `src-tauri/src/fonts.rs`.**
  - It is `#[cfg(windows)]` and uses `windows` 0.62 with `Win32_Graphics_Gdi`, both already enabled
    (`src-tauri/Cargo.toml:27`).
  - `pub fn installed_fonts() -> Vec<FontInfo>`:
    1. `CreateCompatibleDC(None)`.
    2. `EnumFontFamiliesExW` with `LOGFONTW { lfCharSet: DEFAULT_CHARSET, .. }`.
       - The callback takes `lfFaceName` up to the NUL.
       - It skips `RASTER_FONTTYPE` and vector fonts (`font_type == 0`).
       - `monospace = tmPitchAndFamily & TMPF_FIXED_PITCH == 0`: GDI's bit means *variable* pitch.
    3. For each family:
       - `CreateFontIndirectW` (same face, `lfHeight: -16`), then `SelectObject`.
       - `GetTextFaceW` must equal the face, case-insensitive; otherwise `vietnamese: false`.
       - `GetFontUnicodeRanges(hdc, None)` for the size, then again into a `Vec<u32>` buffer (for alignment).
       - Read `cRanges` × `WCRANGE { wcLow, cGlyphs }` into `covers_vietnamese`.
       - Restore the old object, then `DeleteObject`.
    4. `DeleteDC`, then return `tidy_font_list(list)`.

    It never panics. A GDI failure skips that family; a failed enumeration returns an empty list.
  - Add the comment `// ponytail: GDI family names (31-char LF_FACESIZE cut; weight families folded by
    tidy_font_list). DirectWrite families need a new windows feature, i.e. an ARCHITECTURE §1 change.`
  - The command `fonts_installed` in `commands/system.rs` is shaped like `terminal_available_shells`
    (`blocking(|| Ok(crate::fonts::installed_fonts())).await`). It is registered beside it in `main.rs`.
- **Settings, `settings_blocks/terminal.rs`:**
  ```rust
  pub const TERMINAL_DEFAULTS_VERSION: u8 = 1;
  pub const DEFAULT_TERMINAL_FONT: &str = "JetBrains Mono";
  pub const DEFAULT_LINE_HEIGHT: f32 = 1.2; // the value measured in step 1 (a)
  const PRE_T23_FONT_FAMILY: &str = "Cascadia Mono, Consolas, monospace";
  const PRE_T23_LINE_HEIGHT: f32 = 1.0;
  // new last field of TerminalSettings; field-level default = 0 = "stored before M20-T23"
  #[serde(default)]
  pub defaults_version: u8,
  impl TerminalSettings { /// S-VI-18
      pub fn upgrade_defaults(&mut self); }
  ```
  - `Default` sets `font_family` = `DEFAULT_TERMINAL_FONT`, `line_height` = `DEFAULT_LINE_HEIGHT` and
    `defaults_version` = `TERMINAL_DEFAULTS_VERSION`. Everything else is unchanged; `font_size` stays 13.
  - **Detection, exactly.** The field-level `#[serde(default)]` makes a missing field 0, not the struct's 1. Only
    when `defaults_version == 0`:
    - a `font_family` byte-equal to `PRE_T23_FONT_FAMILY` becomes `DEFAULT_TERMINAL_FONT`;
    - `line_height == PRE_T23_LINE_HEIGHT` becomes `DEFAULT_LINE_HEIGHT`;
    - any other value stays;
    - then `defaults_version = 1`.

    A block at version 1 or higher is never touched, so a later explicit 1.0, or the old string, survives restarts.
  - Call site: in `crates/ac-core/src/settings.rs`, right after stored settings are decoded
    (`rg -n "terminal" crates/ac-core/src/settings.rs`). If they are decoded in several places, call it in their
    shared helper. If neither works, write `> BLOCKED:`.
  - Nothing is written on read. The upgraded block is stored at the next terminal save, because the pane writes the
    whole block.
  - `validate()` is unchanged: 1.0..=3.0 still holds.
  - Pin floats with `json!(DEFAULT_LINE_HEIGHT)`, never `json!(1.2)`: an f32 1.2 becomes 1.2000000476837158 in a
    `Value`.
- **IPC:**
  - `Api.fontsInstalled(): Promise<FontInfo[]>`.
  - `TauriApi`: `invoke<FontInfo[]>("fonts_installed")`.
  - `FakeApi`: logs `"fontsInstalled"`, honours `failNext`, and returns a copy of `seed.fonts`.
  - `seed.ts` `fonts` (P = proportional, M = monospace, vi = full Vietnamese):
    - proportional: Arial P vi; Calibri P vi; Segoe UI P vi; Tahoma P vi; Verdana P vi; Wingdings P –;
    - monospace: Cascadia Code M vi; Cascadia Mono M vi; Consolas M vi; Courier New M vi; Lucida Console M –.
  - The `seed.ts` terminal block: `font_family: "JetBrains Mono"`, the new line height and `defaults_version: 1`.
- **UI, `features/fonts/fontStack.ts`:**
  ```ts
  export const BUNDLED = { terminal: "JetBrains Mono", ui: "Geist" } as const;
  export type FontKind = keyof typeof BUNDLED;
  export function fontStack(value: string, kind: FontKind): string;
  export function rowHeightPx(charHeightPx: number, lineHeight: number): number;
  export function groupFonts(list: FontInfo[], kind: FontKind, showAll: boolean, query: string): { full: FontInfo[]; missing: FontInfo[] };
  export function preloadBundledFonts(): void;
  ```
  - `fontStack` builds the CSS family list:
    1. Split on commas, trim, and strip one pair of quotes.
    2. Drop empty names, generic names (`monospace`, `ui-monospace`, `sans-serif`, `serif`, `system-ui`,
       `ui-sans-serif`) and case-insensitive duplicates.
    3. Quote each name with `JSON.stringify`, and add the bundled name when it is absent.
    4. Add the tail: `monospace` for the terminal; `"Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif` for
       the UI.

    For example, `fontStack("Cascadia Mono, Consolas, monospace", "terminal")` =
    `"Cascadia Mono", "Consolas", "JetBrains Mono", monospace`.
  - `rowHeightPx` = `Math.floor(Math.ceil(charHeightPx) * lineHeight)` (xterm's cell at DPR 1).
  - `groupFonts`:
    - the bundled entry is first in `full`;
    - for the terminal with `showAll` off, only `monospace` fonts are kept;
    - the query matches case- and accent-insensitively (NFD, marks removed);
    - `full` holds the `vietnamese` fonts and `missing` the rest, each sorted by name.
  - `preloadBundledFonts` calls `document.fonts?.load('13px "JetBrains Mono"', "aĂẪ")` once (the latin, latin-ext and
    vietnamese subsets). Errors are ignored.
- **UI, `FontPicker.tsx`:**
  `FontPicker(props: { id: string; label: string; kind: FontKind; value: string; size: number; lineHeight: number; onCommit(value: string): unknown })`.
  - **ARIA 1.2 combobox.**
    - The input has `role="combobox"`, `id = props.id` (so deep links keep working), `aria-expanded`, `aria-controls`
      and `aria-activedescendant`.
    - The listbox has up to two `role="group"`s, labelled `look23.full` and `look23.missing`. An empty group is not
      drawn.
    - The bundled option carries the tag `look23.bundled`.
    - Reuse a combobox primitive if `rg -n 'role="combobox"' ui/src` finds one; otherwise build it here.
  - **Keys:**
    - Arrows move; Enter or a click commits; Escape closes and restores the saved value.
    - Enter or blur on typed text commits the trimmed text as typed.
    - A refused save keeps the draft and shows the row error (the T15b rule).
  - **Terminal kind:** a `look23.showAll` Switch beside the field. It is local state and is not saved.
  - **UI kind:** "" shows Geist as chosen, and choosing Geist commits "".
  - **The font list** is fetched once per app run (a module-level promise). A failed call shows `look23.listError`
    with `role="alert"`; typing still works, and the next open asks again.
  - **Preview.** Two lines, `look23.sampleMarks` and `look23.sampleCode`, in `fontStack(active ?? value)`, where
    `active` is the highlighted option while the list is open. The background is `--code-surface` (no new token).
    - Terminal kind: `size`px, with line height `rowHeightPx(measured, lineHeight)`px. `measured` is
      `fontBoundingBoxAscent + fontBoundingBoxDescent` of `measureText("W")` on an `OffscreenCanvas`, or
      `size × 1.32` when there is no canvas (jsdom).
    - UI kind: only the family changes.
  - **Hint**, one at a time, where `{fallback}` is the bundled name:
    - a chosen font with `vietnamese: false` → `look23.lacksMarks`;
    - a typed name that is not in the loaded list → `look23.notInstalled`.
- **Panes:**
  - Terminal:
    - `text("font_family")` (`index.tsx:114`, `:133`) becomes the SettingsRow `terminal.font_family` holding
      `FontPicker kind="terminal" size={s.font_size} lineHeight={s.line_height}`. `text` stays for
      `word_separator`.
    - The search entry adds the keywords "phông", "tiếng Việt" and "Vietnamese".
    - `rows.ts` drops the `attention_highlight` row: T10 removed the ring it drove. The stored value stays.
  - Appearance (`index.tsx:52`): `FontPicker kind="ui"` in the row `appearance.font`. The save still trims.
  - `effects.ts:12`:
    - `--font-sans` = `fontStack(family, "ui")`, and "" still removes the property;
    - it calls `preloadBundledFonts()` once.
- **Terminals:** `TerminalView.tsx` (`xtermOptions`) and `HostTerminal.tsx:40` use
  `fontFamily: fontStack(…font_family, "terminal")`. `HostTerminal` also gets `lineHeight: options.line_height`; it
  passes none today.

- [x] **Failing tests:**
  - Rust `// S-VI-18`:
    - `terminal_defaults_and_serde_contract` (existing; its `// S-SE-3` tag stays):
      - the new font, `json!(DEFAULT_LINE_HEIGHT)` and `"defaults_version":1`;
      - `{}` decodes at version 0 and equals the defaults after `upgrade_defaults()`.
    - `terminal_upgrade_replaces_only_untouched_old_defaults`. Every case ends at version 1:
      - (old font, 1.0) → (JetBrains Mono, new value);
      - (Fira Code, 1.0) → (Fira Code, new value);
      - (old font, 1.4) → (JetBrains Mono, 1.4);
      - (Fira Code, 1.4) is unchanged;
      - " Cascadia Mono, Consolas, monospace" (with a leading space) is unchanged.
    - `terminal_upgrade_runs_once`: a version-1 block holding the old font and 1.0 keeps both.
    - `stored_pre_t23_terminal_block_reads_with_new_defaults` (settings.rs, in a temp folder):
      - a stored pre-T23 block reads back with the new defaults;
      - after line height 1.0 is saved through the normal set path, it reads back 1.0.
  - Rust `// S-VI-17`:
    - `vietnamese_letters_are_134_precomposed`: 134 letters, all distinct, none ASCII, none in U+0300..U+036F.
    - `covers_vietnamese_needs_every_letter`: the full set is true; without U+1ED7 it is false; Latin-1 only is false.
    - `tidy_font_list_folds_styles_dedupes_and_sorts`.
    - `installed_fonts_reads_windows_fonts` (src-tauri, `#[cfg(windows)]`):
      - Consolas and Courier New: monospace, vietnamese;
      - Lucida Console: monospace, not vietnamese;
      - Arial and Segoe UI: not monospace, vietnamese;
      - no name starts with '@', and the list is sorted.
  - UI `// S-VI-17`:
    - `fontStack.test.ts`:
      - `font_stack_appends_bundled_once`;
      - `row_height_matches_xterm`: 17 at 1.2 → 20; 17.16 at 1.2 → 21; 17 at 1.0 → 17;
      - `group_fonts_vietnamese_first_monospace_filter`.
    - `FontPicker.test.tsx`:
      - `vietnamese_complete_fonts_come_first`;
      - `terminal_list_is_monospace_unless_show_all`;
      - `ui_list_shows_every_font`;
      - `bundled_font_first_with_tag`;
      - `typed_name_still_saves`;
      - `escape_restores_saved_value`;
      - `preview_uses_font_size_and_row_height`;
      - `hint_names_fallback_for_missing_marks`;
      - `hint_for_font_not_installed`;
      - `list_error_keeps_typing`;
      - `font_list_requested_once`;
      - `combobox_name_contains_label` (vi and en).
    - `fake.fonts.test.ts`: `fonts_installed_fake_returns_seed_and_fails_on_demand`.
    - `tauri.t23.test.ts`: `fonts_installed_invokes_command`.
    - `Appearance.test.tsx`: `ui_font_stack_appends_geist_and_preloads_bundled`.
  - UI `// S-VI-16`: `terminal_pane_has_no_attention_highlight_row`.
  - Allowed expected-value-only changes: `TerminalView.test.tsx:161` and `:341`, and any test that pins the old font
    string or line height 1.0. Name each one in the commit.
  - In the T23 commit, delete the `- S-VI-17:` and `- S-VI-18:` lines under "Accepted gaps", then regenerate the table.
- [x] **Verify:**
  - `cargo test -p ac-core --all-features terminal_` and `cargo test -p ac-core --all-features fonts`
  - `cargo test -p agent-console fonts` (src-tauri; the CEO reruns it at review, because the gate runs ac-core only)
  - `cargo test -p ac-core --all-features export_bindings`
  - `npm --prefix ui test -- src/features/fonts src/features/settings/panes/terminal src/features/settings/panes/appearance src/features/terminal src/features/hosts src/ipc`
  - `npm run check`
  - Browser (Edge headless, fake UI, DPR 1):
    - the default terminal row is 20px, and the preview row is 20px;
    - both pickers open, in vi and en, dark and light, at 1440×900 and 960×600.
  - Real app (`npm run tauri dev`):
    - the list shows this PC's fonts, and Lucida Console sits under "Thiếu dấu tiếng Việt";
    - with Lucida Console chosen, `echo Ẫ ỗ ữ ặ` shows every mark, from JetBrains Mono.

**Benchmark:**
- Windows Terminal lists installed fonts, monospace only, behind a "Show all fonts" box, and accepts a typed name.
  This matches it and puts Vietnamese-complete fonts first.
- VS Code has only free text (`terminal.integrated.fontFamily`), with no list and no warning. This beats it.
- iTerm2 needs a second "non-ASCII font" picked by hand. Here the bundled JetBrains Mono is always the fallback, so no
  box glyphs appear and there is no second setting.

**Strings** (`ui/src/i18n/settings/look23.{vi,en}.ts`; follow the key prefix and `{name}` syntax of `look15` and
`settings.t.missingShell`):

| key | vi | en |
|---|---|---|
| `settings.look23.full` | Đủ dấu tiếng Việt | Full Vietnamese |
| `settings.look23.missing` | Thiếu dấu tiếng Việt | Missing Vietnamese marks |
| `settings.look23.showAll` | Hiện mọi phông | Show all fonts |
| `settings.look23.bundled` | Đi kèm ứng dụng | Bundled |
| `settings.look23.preview` | Xem trước | Preview |
| `settings.look23.sampleMarks` | Ẫ ỗ ữ ặ · tiếng Việt đủ dấu | Ẫ ỗ ữ ặ · Vietnamese marks |
| `settings.look23.sampleCode` | 0O 1lI {} [] => != | 0O 1lI {} [] => != |
| `settings.look23.placeholder` | Chọn hoặc gõ tên phông | Pick or type a font |
| `settings.look23.noMatch` | Không có phông nào khớp | No matching fonts |
| `settings.look23.lacksMarks` | Phông này thiếu dấu tiếng Việt. Chữ thiếu sẽ hiện bằng {fallback}. | This font is missing some Vietnamese letters. They'll show in {fallback}. |
| `settings.look23.notInstalled` | Máy này không có phông "{name}". Chữ sẽ hiện bằng {fallback}. | "{name}" isn't installed on this PC. Text will use {fallback}. |
| `settings.look23.listError` | Không đọc được danh sách phông. Bạn vẫn gõ được tên phông. | Couldn't read the installed fonts. You can still type a font name. |

### Task M20-T25 (U): Fields and frames as in the approved mocks

> NOTE (CEO 01/12 10:12): the user saw the before/after preview and answered "cũng ổn á"; the product commit is allowed. Two added items: make the scale select fill the 270px column despite its reset control; make the background image tile inset (`--background`, 1px `--input`, radius6) and Choose image a field-height outline button, both inside the column. Also touch `ui/src/features/background/{BackgroundSettings.tsx,background-settings.css,BackgroundSettings.test.tsx}` for this explicit extension. Additional RED cases: `scale_select_fills_the_control_column` and `empty_background_tile_uses_the_field_style`. All six cases must be observed RED before product edits.

> USER ORDER (CEO, 01/12 09:59; user accepted the measured plan): lane B, after T23 MERGED and before T17. Source: `work/ceo-phong-cach/m20-t25-fields-frames.md`. CEO before/after preview: `screenshots/01-12/M20/T25/preview/`. RED tests may run once assigned a slot; the product commit waits for the CEO line confirming the user has seen the preview.

> NOTE (M20B 01/12): caller inventory saved in `work/m20b/t25-field-callers.txt`; compact fields in terminal find, permission/question cards, DB quick-filter/find, sidebar/files/team/watchdog keep 28px, existing fill and 3px focus. Composer uses its own textarea. Ordinary dialog fields follow the shared style; dialog/composer/permission/terminal/DB-grid frames are untouched. Changed guards: native-select 36→32px and segmented decorative input border plus selected-text contrast in `ui/src/ui/primitives.test.tsx`; fixed-column assertions in `ui/src/features/settings/panes/terminal/TerminalSettings.test.tsx` and `panes/shortcuts/shortcuts.test.tsx`; Background Fit wraps inside 270px instead of preserving obsolete 280/240px intrinsic-width rules. These extra test paths track the approved shared-column change. Background Fit keeps automatic height so wrapped options cannot overflow the 32px single-line track. Ordinary settings inputs also fill the column when an adjacent reset appears (the old flex1/128px rule shrank Agent paths); reset buttons wrap below and their tall rows align at the top, while number/color controls keep their existing sizing. The column regression was observed RED before changing this rule. The first 73-file verification observed four additional RED guards: W0 control width, Appearance scale flex, Background Choose variant and the wallpaper surface inventory. Update `ui/src/features/settings/W0.test.tsx`, `panes/appearance/Appearance.test.tsx` and the already-listed Background test to the approved values; add the five newly inset selectors to `ui/src/features/background/surfaces.ts` as opaque so wallpaper never makes fields/transitional tiles translucent. No wallpaper plate formula or override changes.

> NOTE (M20B, CEO R1 CHANGES 01/12): the inline-button inventory found two shared-field mismatches: DB connection Fill (`ui/src/features/db/ConnectionDialog.tsx`) and Add Project's shared `FolderRow` (`ui/src/features/projects/AddProjectDialog.tsx`, clone destination and new-project location). Use existing `btn-sm` for those buttons, with a DB regression and a two-mode Add Project table test in their existing test files. Default footer/standalone/tile buttons keep 36px. Appearance's three shortcut/action pairs gain `.settings-hint-item` with nowrap, allowing breaks between pairs. The PowerShell option track also needs scoped automatic height with a 32px minimum in `panes/terminal/terminal-settings.css`; the shared 32px track, 26px buttons and 270px column stay unchanged. Add the wrapping regression to `styles/fields.test.ts`; its CSS contract still requires CEO browser capture to prove actual containment. R1: all 274 before/after images and 22 compare images personally viewed, reports have no failures; the PowerShell vertical overflow escaped the horizontal-overflow assertion. R2 tests/captures and approval are pending.

**Goal:** match D5/D6/D7 field density and inset surfaces without changing settings behavior.
**Depends:** T23 (MERGED `226afc77`).
**Architecture:** reuse the existing field primitives and settings layout; no new component, dependency, setting, IPC or copy. Native selects and all existing save/validation/error handling remain. The approved shared-primitive route keeps ordinary forms consistent; per-pane duplicate rules would drift, and a component rewrite is unnecessary.

**Files:**
- `ui/src/styles/tokens.css`: add `--h-field: 32px` beside `--h-md` (buttons stay 36px).
- `ui/src/ui/primitives.css`: inset fields, line/padding-sized inputs, 32px non-compact selects, 2px field focus halo, `.input-mono`.
- `ui/src/features/settings/settings.css`: group radius, one control column, tall-row alignment, segmented track and tile.
- `ui/src/features/settings/panes/agents/index.tsx` and `panes/terminal/contrib.tsx`: opt only the Agent path, arguments and environment fields into `input-mono`.
- `ui/src/features/settings/controls.tsx` and `panes/terminal/fields.tsx`: pass an optional standard `className` through TextControl/TextRow to their input/textarea. These extra shared paths are required by the Agent pane's existing callers; other callers keep their classes and behavior.
- Tests: new `ui/src/styles/fields.test.ts`, existing `ui/src/features/settings/panes/agents/AgentsSection.test.tsx` and `ui/src/ui/primitives.test.tsx`.
- `docs/design/DESIGN_SYSTEM.md`: D6 field density, settings radius and field halo; existing historical tasks are not rewritten. Closure: this plan, ROADMAP and regenerated TRACEABILITY.

**Interfaces:**
- `.input`, `.textarea`, `.select`: `background-color: var(--background)`, `box-shadow: none`; field border stays `--input`.
- `.input`: height remains auto, padding uses `--h-field` in the existing UI_AUDIT_4 formula (capital Vietnamese marks must not clip). Textarea keeps its multiline height; compact fields keep 28px and their existing fill/focus.
- `.settings-group-card`: radius `var(--radius-md)` (8px). `.settings-control`: 270px at 1440 and 960, no old 52% cap/240px override; labels may wrap, fields must not overflow. Tall preview rows align at the top.
- `.settings-segmented`: 32px `--background` track with 2px padding; selected tile 26px in `--accent`, border `--input`, no `--control-border`. Existing roles, keyboard navigation and focus remain.
- `.input-mono { font-family: var(--font-mono); }` on the six technical fields in the two Agent cards only.

**Out of scope:** composer, permission card, terminal, DB grid and dialogs' own frames keep their shapes. First inspect every input/select/textarea primitive caller. Preserve the compact fields in those surfaces with scoped rules if needed and record each exception in the NOTE. No new spacing system, colors, content or functionality.

- [x] **Test first:**
  - Inspect all primitive callers and guards; record reach and excluded surfaces before edits.
  - `// S-VI-1, S-VI-3` `fields_are_inset_and_32px`: CSS-text assertions for `--h-field` 32px, all three field fills/shadow-none, line/padding input sizing, non-compact select height and 2px field focus halo. Preserve compact size/fill/focus.
  - `// S-VI-1, S-VI-9` `settings_group_and_column_match_the_mocks`: radius-md, fixed 270px without the 52% cap/240px override, tall font-preview row top aligned.
  - `// S-VI-1` `segmented_is_a_track_with_a_tile`: 32px background track, 2px padding, 26px tile, selected accent/input border rather than control-border.
  - `// S-VI-12` `agent_technical_fields_are_mono`: render both cards and assert input-mono on each path/arguments/environment control; unrelated controls are unchanged.
  - Run those tests in the CEO slot and observe actual RED against the unchanged product. Update the existing native-select test's expected 36px to32px only with the implementation; name that guard in the NOTE.
- [x] **Implement:** minimal changes above; preserve disabled, invalid, keyboard focus, multiline save/Enter/IME handling, the compact sidebar filter and all excluded surface shapes. No product commit until the explicit preview-seen line.
- [x] **Verify:**
  - Assigned slot: `npm --prefix ui test -- src/ui src/styles src/features/settings src/features/fonts src/features/create` (`VITEST_MAX_WORKERS=2`), then `npm --prefix ui run typecheck` and TRACE check.
  - CEO-only before/after shots: 1440 and960, vi/en, dark/light for Appearance, Agent, Terminal and Shortcuts settings, new-session dialog and one DB connection form. Personally view EVERY delivered image and report; crop a field and segmented control in each theme beside the D5 crop.
  - CEO REVIEW; after approval one docs closure with VERIFIED NOTE naming all guard changes, scoped exceptions and evidence. `npm run check` belongs to the CEO gate. No self-merge/push/release.

> VERIFIED NOTE (M20B, CEO APPROVED R2 01/12 12:26, product `638f13be`): the original six requested cases and the full-width reset regression were observed RED before implementation. Focused R1 verification: 73 files / 1205 PASS, typecheck and TRACE clean. R1 image review covered all 274 before/after PNGs plus 22 compare images; F1 inline button height, F2 hint grouping and B-found F3 PowerShell track containment then received six fresh expected RED cases before correction. R2: changed-file suite 65 PASS, UI/styles 239 PASS (299 distinct tests), typecheck/TRACE/diff check clean. All 40 R2 PNGs and the rows/tracks comparison were personally viewed: DB/FolderRow field=button32, each localized hint pair stays on one line, and PowerShell options stay inside the automatic-height track. `r2/report.json` retains 32 successful non-DB scenes and eight harness row-selection errors; corrected `r2/report-db.json` supplies eight successful DB replacements, giving 40 valid scenes, no product/JS/overflow failure. Guard changes, shared callers and compact exceptions are listed in the preceding NOTEs. CEO accepts Fit wrapping inside270, reset below full-width inputs and the decorative input-border/selected-text contrast guard. Evidence: `work/m20b/t25-review-r2.md`, `work/ceo-phong-cach/m20-t25-review-r2.md`, `screenshots/01-12/M20/T25/{before,after,compare,r2}`. Accepted gap: FakeApi browser evidence does not prove native IME, real-app or screen-reader behavior. Final UI/docs gate belongs to CEO; no Rust/IPC change and no Cargo gate required by CEO R1/R2.

> NOTE (CEO R3 01/12 12:48, M20B verified 13:00): the first full UI/docs gate exposed one additional token pin in `ui/src/windows.test.ts:57` (313 files: 3,829 PASS / one FAIL). Update only the expected ordinary-input token from `--h-md` to `--h-field`; retain `height: auto`, line/padding sizing and the compact-field guard for S-GL-11. The gate log was inspected before this change. Assigned recovery run: Windows + UI/styles, 18 files / 250 PASS in37.08s. No product change or new native claim. The required path is named in the test-fix commit body; final full UI proof remains the CEO gate. Future shared-primitive/token tasks run full Vitest once before READY in an assigned exclusive slot.

### Task M20-T26 (U): Ctrl + mouse wheel changes the interface scale

> USER ORDER (CEO 01/12): lane C, after T22 MERGED. Approved specification: `work/ceo-phong-cach/m20-t26-wheel-zoom.md`. CEO15:23 permits LIGHT preparation before T22 MERGED, code/tests authoring only, no runs. No find, prompt recall, drag-and-drop or file links in this task.

> NOTE (CEO ruling 01/12 15:25): the ctrl_wheel_steps test is a sequence from 100: -100 gives110, +100 gives100, +100 gives90. The earlier line "two +100 events from100 give90" was a specification error; one step per100px remains. Tests are staged UNRUN under the LIGHT-prep exception; product edits wait for actual RED in an assigned slot.

> NOTE (W3 01/12 21:05, execution plan; nothing in it needs a CEO ruling): `origin/main` `faddc4b7` is merged into the branch (`e5797a63`); the only conflict was the ROADMAP list (T26 line kept, T17 ticked as on main). Order:
> 1. Run `ui/src/app/wheelZoom.test.tsx` alone and read every failure. Only a fixture mistake may change the test; each one is named in its commit.
> 2. Strings: `ui/src/i18n/settings/zoom.{vi,en}.ts` and `settings.uiScaleWheel` in `u.{vi,en}.ts`.
> 3. `data-wheel-zoom` on the `ImageView` stage.
> 4. New `ui/src/app/wheelZoom.ts`: the pure step counter and the window listener.
> 5. `App.tsx`: the toast inside `changeScale`, and the listener, on while the app is ready (the condition of Ctrl+= and Ctrl+-).
> 6. The Appearance hint item.
> 7. The checks under **Verify**, then the shots.
>
> Choices the spec leaves open:
> - **The counter** sums `deltaY` in px. A wheel in line or page mode counts 100 px per line or page, so one line is one step. A step keeps the remainder, so 150 px then 50 px is two steps. The sum starts again after 300 ms without an event. Wheel up (negative) makes the interface larger. One event can give several steps (200 px is two).
> - **The listener** ignores events without Ctrl and events inside `[data-wheel-zoom]`. For every other Ctrl + wheel it calls `preventDefault()` and `stopPropagation()`, also while no step is due yet, so a pinch never reaches the terminal.
> - **The toast** is shown after the save has succeeded. At 80 and 150 nothing is saved, but the toast still shows the level. A failed save keeps today's error toast and shows no level.
> - **The hint** (CEO R1 01/12 21:47) is `<kbd>Ctrl</kbd> + {key}` in a `.settings-hint-item` span, like the three items above it. `settings.uiScaleWheel` is only the key, "lăn chuột" / "mouse wheel"; the key name stays out of the translation. The test checks the item's `textContent` ("Ctrl + lăn chuột") and the `kbd` inside it. (The first draft was a plain span because the staged test read the span's own text; a test must follow the design.)
> - **Extra Verify** (any Settings pane means the whole folder): `npm --prefix ui test -- src/features/settings src/i18n src/app src/features/files src/features/terminal`.
> - **Cost to watch** (for No-freeze round 2, not for this task): a non-passive wheel listener on `window` can make every wheel scroll wait for the main thread under load. The terminal and the image stage already do this on their own elements.

**Goal:** Ctrl + wheel reuses interface scale steps and shows a translated toast with Reset.
**Depends:** T22 MERGED before normal execution; LIGHT prep exception above.
**Architecture:** reuse App.changeScale, UI_SCALES and flash. Keep native image zoom and terminal scrolling semantics. No new dependency, setting, IPC, or backend change.
**Scope:** listed UI files/tests plus this plan and ROADMAP; i18n split fragments auto-register through the existing glob.
**What is there today (read in code)**

- `App.tsx:93-105`:
  - `changeScale(-1 | 0 | 1)` steps `ui_scale` through `UI_SCALES` = 80, 90, 100, 110, 125, 150;
  - it serialises the saves;
  - `api.setZoom(scale / 100)` applies the scale;
  - keys: `mod+=`, `mod+-`, `mod+0`.
- No code listens for Ctrl + wheel, and the app shows nothing when the scale changes.
- Two wheel handlers exist:
  - `ImageView.tsx:84`: Ctrl + wheel zooms the image, with `preventDefault`;
  - `TerminalView.tsx:539`: the wheel scrolls tmux history, with `preventDefault` + `stopImmediatePropagation`.

**Behaviour**

- Ctrl + wheel anywhere in the window calls the same `changeScale`: wheel up is +1, wheel down is −1.
- **One step per 100 px of summed `deltaY`.**
  - With `deltaMode` 1 (lines), one line is one step.
  - A Windows touchpad pinch sends Ctrl + wheel with small deltas, so they add up.
  - The sum resets after 300 ms without a wheel event.
- **The listener.** It is on `window` in the capture phase (`{ capture: true, passive: false }`). On Ctrl + wheel it
  calls `preventDefault()` and `stopPropagation()`. So over the terminal it changes the scale and never scrolls the
  terminal or tmux.
- **Exception:** over the image viewer, Ctrl + wheel still zooms the image. `ImageView`'s stage gets
  `data-wheel-zoom`, and the window listener does nothing when `event.target` is inside `[data-wheel-zoom]`.
- **Feedback.** Every scale change, from the wheel or from the keys, shows one toast:
  - `flash(t("zoom.level", { n }), { key: "ui-scale", action: n === 100 ? undefined : { label: t("settings.uiScaleReset"), onClick: () => changeScale(0) } })`;
  - stepping replaces the same toast (the same `key`);
  - strings, new file `ui/src/i18n/settings/zoom.{vi,en}.ts`: `"zoom.level"` = vi "Tỉ lệ giao diện {n}%" / en
    "Interface scale {n}%".
- **Settings › Giao diện:** the hint under "Tỉ lệ giao diện" gets one more item, "Ctrl + lăn chuột". This is a new key
  `settings.uiScaleWheel` = vi "Ctrl + lăn chuột" / en "Ctrl + mouse wheel", drawn like the others.

**Files**

- `ui/src/app/App.tsx`: the listener and the toast inside `changeScale`.
  - You may put the listener in a new `ui/src/app/wheelZoom.ts` (a function taking `changeScale`), if `App.tsx` gets
    long.
- `ui/src/features/files/ImageView.tsx`: only the `data-wheel-zoom` attribute on the stage.
- `ui/src/features/settings/panes/appearance/index.tsx`: the hint item.
- `ui/src/i18n/settings/zoom.{vi,en}.ts` (registered like the other split files), plus `settings.uiScaleWheel` in
  `u.{vi,en}.ts`.
- Tests: new `ui/src/app/wheelZoom.test.tsx`.

**Failing tests first (`// S-…` of the UI scale requirement)**

- `ctrl_wheel_steps_the_interface_scale`, checked on a chat element:
  - `deltaY` −100 with Ctrl gives `settingsSet({ ui_scale: 110 })`;
  - after that110, two separate +100 events give100 then90 (CEO ruling above);
  - without Ctrl there is no call.
- `small_deltas_add_up_to_one_step`: four Ctrl wheels of −25 give exactly one step. After 300 ms the sum starts again.
- `ctrl_wheel_over_the_terminal_scales_and_does_not_scroll`: on a tmux terminal, `sessionScroll` is not called and the
  scale changes.
- `image_viewer_keeps_its_own_ctrl_wheel_zoom`: inside `[data-wheel-zoom]`, the scale is not saved.
- `scale_change_shows_level_and_reset`:
  - after one step, the toast "Tỉ lệ giao diện 110%" has "Đặt lại", and clicking it saves 100;
  - at 100 there is no action;
  - three quick steps leave one toast.
- The ends: at 150 a further step up saves nothing; at 80 a further step down saves nothing. The toast still shows the
  level.

**Verify**

- `npm --prefix ui test -- src/app src/features/files src/features/settings/panes/appearance src/features/terminal`
  (tiny or exclusive, by size), typecheck.
- **Shots:** the toast at 1440 and 960, vi/en, dark/light (8). One shot of the Appearance hint line.
- **Accepted gap:**
  - In the browser, the page's own Ctrl + wheel zoom is blocked by our `preventDefault`. That is checked in Edge.
  - The native WebView2 behaviour is checked by the user at the first real-app run.

> VERIFIED NOTE (W3; CEO R1 01/12 21:47, fixed in `6e245d76`; product `31bba722`):
> - The eleven staged tests were RED for the stated reasons (no listener, no toast, no `data-wheel-zoom`, no hint). The terminal test first proves that the plain wheel still scrolls tmux. They are GREEN now.
> - Three mutation checks each flip exactly the intended test: no image exception flips the image test; no `stopPropagation` flips the terminal test; an idle window that never resets flips `small_deltas_add_up_to_one_step`.
> - Two old tests moved, with their reasons in `3cfb020a`: `uiScale.test.tsx` (the level toast of the earlier steps is also a status, so the save error is found by its text) and `Appearance.test.tsx` (the hint).
> - R1, the hint as `<kbd>Ctrl</kbd> + key` like the three items above it, was RED in seven tests and is GREEN: 8 files, 71 tests, typecheck clean.
> - Targeted run before R1: 82 files, 1,235 tests (the whole Settings folder, i18n, app, files, terminal, chat images, ui, a11y, sidebar perf and select, PendingSend, BackgroundSettings, bindings).
> - The CEO's own 48 shots (the toast at three sizes, the 150 end, Reset to 100, the empty scenario, the hint; dark and light, vi and en) were clean.
> - **Accepted gaps:**
>   - Native WebView2 wheel deltas are the user's first real-app check: one notch must make one step at Windows display scale 100% and 150% and at the app's 150%. If the app's own zoom changes the CSS-px delta, the counter should count one step per notch-sized event.
>   - The window listener is non-passive, so the start of every wheel scroll waits for the main thread. It goes to M24 as a candidate cause, to be measured under load before any change.
>   - FakeApi proves no IME or screen reader.

---

### Task M20-T17 (U): Host tools out of Settings

> NOTE (CEO DECISION 30/11 15:03, recorded by M20B 01/12): Backups moves unchanged to one global tab on this computer only. Its per-host backup actions and complete local history remain available, including history without a configured host; Settings opens that local tab. WSL/SSH panels do not repeat the global component. A per-host tab with a filtered list is a later improvement.

**Files:**
- `ui/src/features/settings/panes/hosts/index.tsx`.
- Moved, with their tests, from `panes/hosts/` to `ui/src/features/hosts/`: `SshKeys.tsx`, `WslDistros.tsx` and `Backups.tsx`.
- `ui/src/features/hosts/HostPanel.tsx` and `host-panel.css`.
- New strings: `ui/src/i18n/settings/look17.{vi,en}.ts`.

**Depends:** T16.

**Interfaces:**
- **Settings › Máy keeps:**
  - the host list (enable, add, remove);
  - the defaults;
  - the folder field. It saves on blur or Enter when valid, and the "Lưu thư mục" button goes.
- **One control per state:** "Đã bật" is shown the same way on every row.
- **HostPanel gains tabs** beside "Tổng quan" and "Đĩa" (`HostPanel.tsx:231`):
  - "Khoá SSH", on this computer;
  - "Distro WSL", on this computer when WSL exists;
  - "Sao lưu", on the hosts where `Backups` applies today.
- **The components move unchanged**, with the same props and tests. One row in Settings › Máy links to each tab, for example "Quản lý khoá SSH ›".

- [x] **Failing tests** (`// S-VI-12`):
  - `settings_hosts_has_no_management_tools`;
  - `host_panel_has_ssh_wsl_backup_tabs`;
  - `folder_saves_on_blur_when_valid`;
  - `settings_link_opens_the_tab`.
- [x] **Verify:**
  - `npm --prefix ui test -- src/features/hosts src/features/settings/panes/hosts`
  - `npm run check`

**Benchmark:** Docker Desktop and Portainer put the tools for a machine on that machine's page; settings hold preferences only.

> VERIFIED NOTE (M20B, CEO APPROVED R2 01/12 15:24, product `fb1735f0`): initial tests observed 14 expected failures before implementation. The three tools and their tests moved with import-only changes; global local backup history and per-host actions remain unchanged under the preceding CEO decision. Local WSL tabs require positive host-list or host-info evidence; pending detection shows no false absence hint. Folder autosave retains the Rust path rules, pending deduplication, draft and error on refusal, and explicit Enter retry without stealing focus after blur. Local enabled state uses the same checkbox as remote rows, checked and disabled. The extra `SettingsConsistency.test.tsx` guard follows that approved uniform state instead of the obsolete badge; existing remote/M21 behavior remains. R1 focused evidence totals 19 files / 322 distinct passing tests across the recorded runs, not one final 322-test run. CEO R1 F1-F3 and optional N1 then produced five expected RED cases before correction: no asynchronous refocus, the exact plain vi/en validation text, local HostPanel width720 (remote520), and the pending-probe hint. Fresh R2 focused run: 14 files / 257 PASS in25.13s, typecheck and diff check0. All64 R1 and32 R2 original PNGs were personally viewed at1440/960, dark/light, vi/en through all scroll parts; both reports have zero missing PNGs, failures, horizontal overflow or clipped controls. R2 SSH fields and backup history remain readable in the wider local panel. Evidence: `work/m20b/t17-review.md`, `t17-r2-{red,green,typecheck}.log`, `work/ceo-phong-cach/m20-t17-review-r2.md`, `screenshots/01-12/M20/T17/{ceo-r1,ceo-r2}`. Accepted gap: these are FakeApi Edge captures; native WSL/SSH, real-app, IME and screen-reader behavior are not verified. Closure ticks record the approved product with this gap; the final UI/docs merge gate belongs to the CEO and is pending. No Rust/IPC change or B full-check claim.

> NOTE (M20B, CEO gate recovery 01/12): the first fast gate found two T17 issues: the old `ui/src/features/settings/HostsSection.test.tsx` guard still expected a badge and one global Enabled checkbox, and the folder control passed a generated id to SettingsRow, which also registered an unplanned search row. The existing no-placeholder registry test and a new focused metadata/accessibility regression both observed RED before the local fix. Remove the folder useId and id props only; its explicit accessible name and SettingsRow description/error/aria-invalid wiring remain covered. Scope the old guard to Ubuntu and the checked, disabled local checkbox, keep detection assertions and require no badge. This extra test path is necessary for the approved uniform-state design; the registry guard, shared primitive and DB code stay unchanged. Fresh recovery: all Settings and Hosts plus DbQuery once, 43 files / 759 PASS in 111.54s with two workers; typecheck, regenerated TRACE and diff check clean. The gate also had one unrelated DB completion failure; CEO owns that rare race, and the unchanged test passed in this run. CEO 16:59 waived recapture because this fix changes metadata only. Logs: `work/m20b/t17-r3-{red,green,static}.log`. The accepted native gap remains; the replacement fast gate is still pending.

---

### Task M20-T18 (U+R): Settings pane fixes

> NOTE (CEO scope rulings, 01/12/2026 21:00; full text `work/reviews/m20-t18-q1-q2-ruling.md` in the dossier): **Q1 YES.** `PROJECT_COLORS` (UI `colors.ts`) and its Rust mirror in `model.rs` stay untouched: they remain the legacy list and the database-connection palette (`pgclient/connect.rs:161` validates against it, and T19 works in `features/db/*`). `colors.ts` gains `PROJECT_SWATCHES` and `projectDisplayColor()`; `projects.rs` update accepts `""` as "no colour" and add stores `""`; the fake API follows. Extra paths approved, to be named in the commit message as the reason: `ui/src/features/sidebar/ProjectMenu.tsx`, `ui/src/features/sidebar/ProjectRow.tsx` and their tests, `crates/ac-core/src/projects.rs`, `crates/ac-core/tests/project_add.rs`, `ui/src/ipc/fake.ts` and `ui/src/ipc/fake.projects.test.ts`, SPEC S-SB-8 wording, and `docs/design/DESIGN.md` only if it repeats "6 swatches". Conditions: (1) every place that draws a project colour goes through the helper, listed in the execution plan; (2) the six hex values, their hue distance and their contrast are in the plan before the tests; (3) focused Rust tests, then `cargo test -p ac-core --all-features --lib` once in the own target; (4) the seed keeps the legacy colours and has one `""` project. **Q2 option C.** UI only. One window helper serves the cards and the fake's token days. The period select is always visible in the cards header, also before the opt-in. The lifetime counter is a muted footnote outside the period. **One REVIEW and one gate** (a full gate, because of Rust). Before READY: the whole `src/features/settings` and `src/features/sidebar`, and typecheck.

**Files:**
- Panes (`ui/src/features/settings/panes/`): `git/index.tsx`, `source-control/*`, `cleanup/index.tsx`, `stats/*`, `projects/*`, `accounts/*`, `about/index.tsx`, `session-search/*`.
- Projects colours: `ui/src/features/sidebar/colors.ts`.
- Rust and bindings: `crates/ac-core/src/settings_blocks/cleanup.rs` (`enabled: Option<bool>`) and the regenerated `ui/src/bindings/CleanupSettings.ts`.
- Their tests.
- New strings: `ui/src/i18n/settings/look18.{vi,en}.ts`.

**Depends:** T14 and T15 (lane order: after T17).

**Interfaces (review C1):**
- **Git:**
  - The command templates save on blur or Enter when valid, so the Save button goes. All settings now share one save model (S-SE-1).
  - The base branch has one name: "nhánh gốc".
  - "Tên nhánh" appears once.
- **Dọn dẹp worktree:**
  - A master switch, "Tự dọn worktree".
  - The effective value is `enabled.unwrap_or(merged || unchanged || inactive)`. Today's behaviour is kept, without a migration (`cleanup/index.tsx:37`).
- **Thống kê:** one period applies to every card and is named in the header. "0 agent · 11 giờ 30 phút" can no longer appear.
- **Dự án:**
  - **Palette (`colors.ts`):** "Không màu" (the default) plus six muted colours that avoid the state hues and cyan. A stored colour from the old palette maps to the nearest new colour when drawn, with no migration.
  - **Cards:** the two untitled cards get headings.
  - **"Mẫu ticket":** presets "ABC-123" (Jira / Linear) and "#123" (GitHub). A regex is asked for only under "Tuỳ chỉnh".
  - **"Độ tin cậy: Kế thừa":** says what it inherits.
- **Tài khoản:** the "Liên kết" chip no longer looks like a button.
- **Giới thiệu:** a "Sao chép thông tin" button copies the version, OS, CLI versions and the data folder.
- **Lịch sử và tìm kiếm:** the sentence printed twice is printed once.

**Execution plan (W2, 01/12/2026, branch base `faddc4b7`).** Slices run in this order, each test first, each RED before its code. Product code waits for the CEO's gate END and a START line.

**A. Where a project colour is drawn or written** (condition 1; `grep` of non-test `ui/src` for `project.color`, `--project-color`, `PROJECT_COLORS`, `monogram`):
- `features/sidebar/ProjectRow.tsx:49`: the monogram sets `--project-color` and `has-project-color`.
- `features/settings/registry.ts:39` → `features/settings/SettingsNav.tsx:20`: the Settings nav tile of a project.
- `features/sidebar/ProjectMenu.tsx:31-40`: the ⋯ menu swatches (`aria-pressed`, write).
- `features/settings/panes/projects/index.tsx:72`: the Settings › Dự án swatches (`aria-pressed`, write).
- The only CSS that reads `--project-color` is `features/sidebar/sidebar.css:126-128`, shared by the first two.
- No other component reads `project.color`: the session header, split view, palette, new-session dialog and title bar draw none.
- Unchanged, still `PROJECT_COLORS`: database-connection colours (`db/ConnectionDialog.tsx`, `ConnectionList.tsx`, `DbView.tsx`, `ipc/fake.ts:282,3655`, `ipc/seed.ts:276-278`).
- Data paths that follow the new rule: `ipc/fake.ts:1470` (update accepts `""`), `ipc/fake.ts:2522` (add stores `""`), `ipc/seed.ts:315` (seed), `crates/ac-core/src/projects.rs:232-239` and `:451`.
- Test: `every_project_colour_goes_through_the_helper` renders the sidebar row, the Settings nav tile and both pickers with a legacy colour, a swatch, `""` and an unknown hex, and expects no raw stored value in any `--project-color` or swatch style.

**B. The six swatches** (condition 2), measured by a Node script that reads `tokens.css` (the tests recompute every number):
- State hues in `tokens.css` (HSL degrees): red 0 (window-close 355), orange "needs you" 17-27, amber 35 light and 39 dark, green 145 light and 153 dark, cyan, link and ring 194-197. Every swatch is at least 33° from all of them. The hues from 327° up through 72° (red, orange, amber) and from 112° through 230° (green, cyan, link) are closed; an olive above 14% saturation reads as green, so the warm neutral stays at 14%.
- `glyph` is the monogram letter, 60% swatch + 40% `--foreground` (the mix in `sidebar.css:128`), on `--hover-fill`. The bar is the AA text ratio 4.5:1, above the CEO's 3:1 floor. `fill` is the swatch circle against the weakest of `--popover`, `--card`, `--background`, `--sidebar`, at least 3:1 (WCAG 1.4.11). The smallest OKLab distance between two swatches is 0.112.

| # | Name | Hex | Hue | S / L | OKLCH C | Nearest state hue | Glyph light / dark | Fill light / dark |
|---|---|---|---|---|---|---|---|---|
| 1 | sage | `#818c69` | 79° | 14% / 48% | 0.052 | 39.7° | 6.05 / 7.59 | 3.24 / 4.98 |
| 2 | slate | `#676a79` | 230° | 8% / 44% | 0.024 | 34.4° | 7.94 / 6.19 | 4.87 / 3.31 |
| 3 | blue | `#7e86b4` | 231° | 26% / 60% | 0.070 | 35.6° | 6.00 / 7.63 | 3.20 / 5.04 |
| 4 | indigo | `#6f56b3` | 256° | 38% / 52% | 0.142 | 60.6° | 8.33 / 5.88 | 5.22 / 3.10 |
| 5 | orchid | `#ba6bbd` | 298° | 38% / 58% | 0.146 | 57.2° | 6.07 / 7.45 | 3.22 / 5.02 |
| 6 | mauve | `#9c4f80` | 322° | 33% / 46% | 0.119 | 33.2° | 8.12 / 5.96 | 4.96 / 3.25 |

- `projectDisplayColor(stored)`: `""` or an invalid string gives `""` (no colour, no tint); a swatch gives itself; a legacy hex gives its frozen swatch: `#b45309` → `#9c4f80`, `#2563eb` → `#6f56b3`, `#4d7c5f` → `#676a79`, `#7c3aed` → `#6f56b3`, `#be185d` → `#9c4f80`, `#475569` → `#676a79` (the nearest in OKLab); any other valid 3- or 6-digit hex gives the nearest swatch in OKLab. Comparison ignores case and expands `#rgb`. The picker order is "Không màu" then `Màu 1..6` in the table order. Nothing writes on render.

**C. Slices, contracts and tests.**
1. **Git** (`panes/source-control/contrib.tsx`, `source-control.css`, `source-control.test.tsx`).
   - The recipe fields commit like `TextRow`: the agent select on change; the arguments field and the template textarea on blur or Enter. Shift+Enter is a newline in the textarea. No commit while an IME composes (`composing(e)`). An unchanged value writes nothing.
   - While a field's write is pending it is `readOnly` and `aria-busy` and keeps focus. The fieldset is no longer `disabled`.
   - Valid means the core's limits (`settings_blocks/source_control.rs:101-110`): template 1-8000 characters and not blank, arguments at most 2000. An invalid value shows a localised message, writes nothing and keeps the draft. A blank template is refused because autosave removes the deliberate Save click.
   - Every write goes through one queue and reads the latest block at call time, changing only its own key: the two cards, the advanced template and the other controls never overwrite one another. A refused write keeps the draft and the error; the next blur or Enter retries; a success clears the error.
   - Variable chips still insert at the caret and only change the draft.
   - The Save, Discard, "Unsaved changes", "Saved" and "Saving…" controls go, with their keys `settings.g1.save`, `saving`, `saved`, `unsaved` and `discard`.
   - Words (vi): "Cập nhật nhánh chính cục bộ trước khi tạo" becomes "nhánh gốc"; the recipe card title `settings.g1.branch_name` becomes "Đặt tên nhánh", so "Tên nhánh" is only the title of the prefix group.
   - Tests: `git_templates_save_on_blur`, `invalid_template_is_not_saved`, `git_pane_names_the_base_branch_once` (vi), and the Save-button tests of `source-control.test.tsx` rewritten without losing a validation, retention or deep-link assertion.
2. **Cleanup** (`settings_blocks/cleanup.rs`, `panes/cleanup/index.tsx`, `ui/src/features/cleanup/enabled.ts`, `ipc/seed.ts`, `ipc/fake.ts`, `bindings/CleanupSettings.ts` generated).
   - `enabled: Option<bool>`, serde default `None`; `CleanupSettings::enabled()` becomes `self.enabled.unwrap_or(merged || unchanged || inactive)`. The scheduler, `preview` and `run` already call it, so one change gates every automatic run (`cleanup.rs:598,713,821,848`). `rules_hash()` and `only_narrows()` do not include `enabled`: turning the switch off or on never widens what a reviewed run removes, so it neither asks for nor invalidates a review. The server still keeps the confirmation fields on every block write. A manual review and cleanup stay available while the switch is off.
   - UI: a switch row "Tự dọn worktree" (`cleanup.enabled`) opens the rules group. It writes the whole block with `enabled` set, never sets the "rules changed" notice, and rescans. Rule rows stay editable while it is off and a short line says the saved rules are paused. The pane, the fake preview and the fake confirmation use the one helper `cleanupEnabled(block)` (pane line 37, `fake.ts:1057` and `:1098`).
   - Tests: Rust `cleanup_enabled_absent_means_any_rule` (absent or null with no, one and several rules; explicit true with no rule; explicit false with every rule keeps the rules through a JSON round trip; old JSON without the key; `rules_hash` unchanged by `enabled`) and `automatic_run_is_inert_while_the_master_switch_is_off` in `cleanup.rs` (a reviewed rule set removes nothing on an automatic run; a manual run still works). UI `cleanup_master_switch_keeps_old_behaviour`. Then `export_bindings` and a diff of every generated file.
3. **Stats** (`panes/stats/index.tsx`, `stats.test.tsx`, new `ui/src/features/usage/period.ts` and `period.test.ts`, `ipc/fake.ts`).
   - `periodStart(range, now)` returns the UTC midnight of the first day (today and the N-1 days before it, as the core's `collect`: 7 → 6, 30 → 29, 90 → 89) and `null` for "all". `ipc/fake.ts:2823` takes its day counts from the same module, so the fake's token days and the cards cannot disagree.
   - The "Agents spawned" card counts the non-blank sessions in the store created on or after the start; "Time agents worked" adds the `updated_at - created_at` of that same set. A session created before the start counts in neither, even if it was active inside. The hint under Time says it counts the sessions started in the period and includes idle time. Both cards are "-" while the store is loading or failed; with no session, no lifetime count and no store data the first-run empty state stays.
   - The Range select (`usage.range`, same setting, same id) leaves the opt-in group for the header of a new "Tổng quan" group that holds the two cards. It is always visible, also before the opt-in. The token group title names the same period. The lifetime counter and "Theo dõi từ" become one muted line outside the period that says deleted sessions are included.
   - Tests: `stats_cards_share_one_period` (fixed clock; inside, outside, exactly on the first millisecond, one millisecond before, crossing; blank sessions; opt-in off; empty store; loading and failed; a range change updates both cards at once) and `usage_period_matches_the_core` in `period.test.ts`.
4. **Projects** (`sidebar/colors.ts`, `ProjectMenu.tsx`, `ProjectRow.tsx`, `settings/registry.ts`, `SettingsNav.tsx`, `panes/projects/index.tsx`, `workflow.tsx`, `projects.rs`, `fake.ts`, `seed.ts`, their tests).
   - Palette and helper as in B; both pickers show "Không màu" plus the six swatches; `aria-pressed` follows the display colour; the nav tile and the sidebar row draw the display colour and no tint for "".
   - Rust: `projects.rs` update accepts `""`, still refuses a bad hex with `UnknownProjectColor`; add stores `""` and drops the `PROJECT_COLORS` import. Focused tests in `tests/project_update_remove.rs` and `tests/project_add.rs`, then `cargo test -p ac-core --all-features --lib` once.
   - The fake follows the same two rules. The seed keeps the legacy colours for projects a and b and gives project c `""`.
   - Cards: the paths and trust group is "Chia sẻ và tin cậy"; the ledger group is "Sổ công việc".
   - "Mẫu ticket": a select "Không nhận diện", "ABC-123 (Jira, Linear)" = `\b[A-Z][A-Z0-9]{1,9}-\d+\b`, "#123 (GitHub)" = `#\d+`, "Tuỳ chỉnh". The regex field exists only under "Tuỳ chỉnh". A stored pattern equal to a preset shows that preset; any other stored pattern shows "Tuỳ chỉnh" with the text exactly as stored. Choosing a preset or "Không nhận diện" saves at once (`null` for none); the custom field saves on blur or Enter, keeps the draft and the core's error when refused, and keeps the sibling config (the existing latest-project writer).
   - "Độ tin cậy": the inherit option reads "Kế thừa: tin cậy" or "Kế thừa: không tin cậy" from `agents_launch.trust_workspace`; the stored value stays `null`.
   - Tests: `project_palette_has_no_state_hue` (recomputes B from `tokens.css`), `old_project_colour_maps_to_new`, `every_project_colour_goes_through_the_helper`, `project_pickers_offer_no_colour_and_six_swatches`, `project_colour_is_never_written_on_render`, `new_project_has_no_colour` (fake and Rust), `ticket_presets_fill_the_pattern`, `trust_inherit_names_the_global_value`, `project_cards_have_headings`. The monogram tests in `Sidebar.look06.test.tsx` and `SettingsPage.test.tsx` move from `PROJECT_COLORS` to `PROJECT_SWATCHES` with the same 4.5:1 bar.
5. **About, Accounts, Search**.
   - About: a "Sao chép thông tin" row copies lines `Termplex <version>`, the operating system, Git, Claude Code, Codex, WebView2 and the data folder, with the labels the pane already shows (`settings.about.*`) and the values it shows (`health`, `info`). A missing CLI reads `settings.health.notFound`; health that never answered reads "Không đọc được". The button waits for `info`. Success shows a status line for three seconds; a clipboard refusal or a missing clipboard shows an alert and never says "copied". The operating system comes from the WebView's own user-agent data (`userAgentData` and its `platformVersion` to tell Windows 11 from 10, else the `userAgent` text); there is no native call and none is added. The row says the data folder is included.
   - Accounts: the "Liên kết" mark becomes plain muted status text (no fill, no border, no button role, no tab stop); the select, sign-in-again and remove buttons are unchanged.
   - Search: the off sentence is printed once, in the status hint. The "Tìm nội dung phiên" row describes the button: "Tìm nội dung hội thoại trong bảng lệnh." when on, "Bật tìm kiếm ở trên để dùng." when off; `settings.s.searchOn` goes.
   - Tests: `about_copies_diagnostics` (version, OS, CLI versions, data folder; missing-field wording; clipboard rejection and absence), `account_link_status_is_not_a_button`, `session_search_prints_its_state_once` (on, off, error).
6. **Words.** New keys in `ui/src/i18n/settings/look18.{vi,en}.ts`, found by the existing glob. Texts that replace an old key are changed in place so no dead key stays. The glossary guard (`i18n.test.ts`) must pass.
7. **Checks before READY.** The changed test files, then the whole `ui/src/features/settings` and `ui/src/features/sidebar`, `npm --prefix ui run typecheck`; `cargo fmt --all -- --check`, clippy, the focused Rust tests, `cargo test -p ac-core --all-features --lib` once and `export_bindings`, all in `D:/ac-targets/w2`; `node scripts/traceability.mjs`, then `--check`.
8. **Screenshots for the review.** Settings › Git, Dọn dẹp, Thống kê, Dự án, Tài khoản, Giới thiệu and Lịch sử, plus the sidebar ⋯ colour menu; 1440×900 and 960×600 (1280×720 for Thống kê and Dự án); dark and light; vi and en; the loading, empty and error states of Thống kê. FakeApi on an own Vite port.

**D. Files outside the T18 list, each with its reason for the commit message.** Approved by the CEO: the Q1 paths above. Consequential, no product behaviour of their own: `ui/src/ipc/seed.ts` and `ui/src/ipc/fake.ts` (the regenerated `CleanupSettings` needs `enabled`; the fake mirrors `enabled()`), `ui/src/features/cleanup/enabled.ts` (the one helper), `crates/ac-core/src/cleanup.rs` (a test only), `ui/src/features/usage/period.ts` (the one window helper), `ui/src/features/settings/registry.ts` and `SettingsNav.tsx` (the nav tile), the old tests that pin raw colours or Save buttons, and the keys changed in place in `g1`, `g2`, `s` and `look14`.

**E. Known gaps and risks.**
- The doc comment on `model.rs:88-90` and the header of `colors.ts` still say the six legacy colours are "the project colours"; `colors.ts` is corrected, `model.rs` is not touched, to keep the shared-path run out of T18.
- The operating system is read from the WebView, not from the OS: no build number, and no native proof. FakeApi cannot prove the clipboard or the user-agent data of the real window.
- IME, screen-reader and focus behaviour on the real window are not proved by jsdom; the tests send composition events and check roles and names only.
- The legacy colours of existing projects stay stored as they are. Several legacy colours map to one swatch (three pairs collapse), so projects a user told apart by colour can look alike until they pick a new one. Nothing is migrated.
- Wording of the Git base-branch names follows the plan line literally; any other "nhánh mặc định" is a Git term for the repo's default branch and is left.

- [x] **Failing tests** (`// S-VI-12`, `// S-SE-1`):
  - `git_templates_save_on_blur`;
  - `cleanup_master_switch_keeps_old_behaviour`;
  - Rust `cleanup_enabled_absent_means_any_rule`;
  - `stats_cards_share_one_period`;
  - `project_palette_has_no_state_hue`;
  - `old_project_colour_maps_to_new`;
  - `ticket_presets_fill_the_pattern`;
  - `about_copies_diagnostics`.
- [x] **Verify:**
  - `npm --prefix ui test -- src/features/settings src/features/sidebar/colors`
  - `cargo test -p ac-core --all-features cleanup`
  - `cargo test -p ac-core --all-features export_bindings`
  - `npm run check`

**Benchmark:** VS Code saves every setting the same way. "Copy diagnostics" in GitHub Desktop and Discord.

> VERIFIED NOTE (W2; CEO R1 APPROVED 02/12 01:17 at `e114cda1`, no required change; review `work/reviews/m20-t18-review-r1.md`; product `e114cda1`):
> - Every slice was RED for the stated reason before its code. Git and Cleanup (UI): 13 failed (cleanup 4 of 39, source-control 9 of 13). Cleanup (Rust): the two new core tests failed. Stats: 7 failed (`period` 2 of 2, `stats` 5 of 24). Projects (UI): `colors` 4 of 8, `ProjectColor` 4 of 4, `projects.look18` 11 of 11, and the fake test. Projects (Rust), against the original `projects.rs`: `project_add` 2 failed and `project_update_remove` 1 failed (cargo stops at the first red binary, so the second ran in its own RED). About, Accounts and Search, against the original product files: 9 failed (`os` 3, About 4, Accounts 1, session-search 1). All are GREEN now.
> - Rust window (02/12 00:39-01:01): `project_add` 6 of 6, `project_update_remove` 10 of 10, `export_bindings` 290 passed with only `ui/src/bindings/CleanupSettings.ts` changed (the doc comment), `cargo clippy -p ac-core --all-targets -- -D warnings` 0, `cargo fmt --all -- --check` 0. The `ac-core` lib once: 1736 passed, 2 failed, 2 ignored. The two are timing tests of files T18 does not touch, `hosts::watchdog::tests::hung_tmux_socket_does_not_fail_the_scan` and `team::tests::cancel_releases_everything_as_before`; each passed alone 3 of 3. The CEO noted both as load-flake candidates (02/12 01:17): they are not T18's.
> - UI window (01:02-01:14): slice 5 `os` 3/3, `AccountsSection` 7/7, `AboutSection` 9/9, `session-search` 15/15, the last two after fixing three bugs of my own in those tests (the first GREEN run found them; product code did not change). The folders `settings`, `sidebar`, `cleanup`, `usage` and `ipc`: 113 of 114 files (the failing file ran before its test fix). Typecheck 0, twice. 116 pictures (vi and en, dark and light, 1440x900, 1280x720, 960x600) with page overflow 0 and console errors 0. `npm run check` is the FULL gate's, as ordered (Rust is touched).
> - The CEO accepted the seven decisions as made: a blank template is refused; the Range select is visible with both analytics switches off (Q2); the OS comes from the WebView, with no native call; "Copy info" succeeds through the toast and fails through an alert; legacy colours collapse (three pairs) and are never rewritten; the colour row reads "Color"; `settings.s.total` carries the period.
> - **Accepted gaps and follow-ups:**
>   - N1, the agent select race: choosing B and then the stored A again, within one save's latency, drops the change back to A, because `commit` returns early on `text === saved[field]` while B is still in flight. B stays stored and shown, so the user is not misled. Follow-up: skip the early return while a write of that field is in flight; test A to B to A with a held save stores A.
>   - N2, two possible older overflows at 1440 light en: "Branch upstream" in "Default compare base" past its segmented control, and the "Worktree location" placeholder cut ("…beside the reposito"). T18 touches neither row: the markup is in files and en keys that T18 did not change (`settings.g1.compareBase`, `settings.g2.root*`; the only `g1.en.ts` change is the five removed Save keys). They are older and go to T20's small-window pass. Checked by the diff, not by a picture of main.
>   - N3, the Stats lifetime line reads "0 sessions since <page load>" in the preview because FakeApi counts from its own start; in the real app it can show fewer sessions than the period cards when tracking began recently. The line says what it counts. Accepted.
>   - Not proved by jsdom: IME, a screen reader, real-window focus, a native OS name.

---

### Task M20-T18a (U): The agent select keeps the last choice

> Follow-up of T18's note N1 (CEO, 02/12/2026 03:50: "a tiny task: its own branch off main, one vitest file, one REVIEW"). Branch `m20/t18a-agent-select-race`, base main `51bdcf0a`.

**Files:**
- `ui/src/features/settings/panes/source-control/contrib.tsx` (`RecipeEditor.commit`).
- Its test: `ui/src/features/settings/panes/source-control/source-control.test.tsx`.

**Depends:** T18 (merged).

**The defect.** The agent select of a recipe saves when it is chosen. The text fields are read-only while their save is held (T15c), but a select stays changeable, so a second choice can arrive while the first write is in flight. With A stored, choose B, then A again: `commit` sees `text === saved[field]` (`saved` is still A) and returns before it queues anything, so B's write lands and B is what is stored and shown, although A was the last choice. The window is one save's latency, so the race is rare in use; the test opens it by holding the save.

**Interfaces.** None change. In `commit`:
- A value equal to `saved[field]` means "nothing to save" only when no write of that field is in flight. Otherwise it is queued like any other change, behind the one in flight (`inOrder`), and it reads the block that write saved.
- `inflight.current[field]` holds the newest write of the field as an object, and each write compares its own object with it. Only the newest write reports its end: it shows its error and clears `pending` only while it is still the newest. An older write that fails stays silent (the newest one decides what the user sees), and the field stays busy until the newest write ends. Without this, the first change alone would end the busy state when the older write ends while the newest is still in flight, and would show the refusal of a write the user has already replaced.
- Unchanged: the early return for the same text as the one in flight (a blur after Enter), the core's limits, the read-only text fields, the order of the writes.

- [x] **Failing tests** (`// S-SE-1`, in the one test file):
  - `agent_select_keeps_the_last_choice`: B, then the stored A again, while B's save is held. The second write runs after the first one landed, the field stays busy until it ends, and A is stored and shown;
  - `superseded_agent_write_stays_silent`: B's save is refused while A, chosen after it, saves. No alert is shown, and A is stored and shown.
- [x] **Verify:**
  - `npm --prefix ui test -- src/features/settings/panes/source-control`
  - `npm run check`

**Not in this task:** pictures (no visual change), Rust, and any other control of the pane.

> VERIFIED NOTE (W2; CEO R1 APPROVED 02/12 04:13 at `a12dff74`, no required change and no note; review `work/reviews/m20-t18a-review-r1.md`; product `2f4ab259`):
> - Both tests were RED for the stated reason against the original `contrib.tsx`, one vitest file with one worker: 2 of 15 failed, `agent_select_keeps_the_last_choice` ("the last choice was never written: expected settingsSet to be called 2 times, but got 1 times") and `superseded_agent_write_stays_silent` ("the error of a write that was replaced: expected the error element to be null"); the other 13 passed. GREEN: 15 of 15. The neighbours, one file at a time: `SettingsPage` 26/26, `W0` 29/29, `AgentsSection` 26/26. `npm --prefix ui run typecheck` 0, twice. Window 02/12 03:59-04:06; no cargo, no Vite.
> - Mutations of the fix, one file at a time (`contrib.tsx` put back and compared after the run): the original fails both tests; the two reports of an older write put back (its error always shown, busy always cleared) fails both; only the busy report put back fails the first; only the error report put back fails the second; the early return put back fails both. Each half of the change is pinned by its own test.
> - The first mutation run showed 4 failures instead of 2: a failing test left its held write unreleased, and the pane's write queue (`inOrder`) is one module-level chain for the whole file, so the tests after it hung. The two new tests now release what they hold in `afterEach`.
> - The CEO traced `commit` by hand (B then A while B is held; B, A, B; B refused after A replaced it) and did not veto the rule that only the newest write of a field reports its end: its busy half is part of the fix, and its error half covers the same race.
> - **Accepted gaps:** none new. jsdom opens the race by holding the save; the real core is not run, and the window in use is one save's latency. No picture: nothing visual changes. `npm run check` and the whole vitest are the FAST gate's.

---

### Task M20-T19 (U): Database screen

**Files:**
- Database (`ui/src/features/db/`): `DbView.tsx`, `ConnectionList.tsx`, `DbTree.tsx`, `db.css`, and the highlight colours in `editor/*`.
- `ui/src/state/ui.ts` (`sidebarIsCollapsed`, line 304) and `ui/src/app/App.tsx`.
- `ui/src/styles/tokens.css`: remove `--status-success-bg` and `--status-success-border`, which have no user after this task.
- Their tests.
- New strings: `ui/src/i18n/db/look19.{vi,en}.ts`.

**Depends:** T03, and lane A's **T05** (`App.tsx`) and **T09** (`state/ui.ts`). M17 is closed: M17-T11 changed
`DbView.tsx`, `DbQuery.tsx` and `ui/src/features/db/grid/ResultsGrid.tsx`.

**Interfaces (S-VI-13; Appendix C §11):**
- **One side panel:**
  - While the database view is open, the app sidebar shows as the 60px rail. `sidebarIsCollapsed` also counts `view === "db"` unless the user pinned the sidebar open.
  - Leaving the view restores the sidebar.
  - `Ctrl+B` opens the sidebar over the view.
- **Connection list:**
  - rows 28px;
  - the environment tag is text only: "PROD" in `--destructive-text`, "STAGING" in `--status-warning-text`, no tag for dev;
  - the coloured dot (`.db-connection-dot`) goes, and so do the tinted tags (`db.css:26-29`).
- **Tree:**
  - its header is the open connection's name (it was "Cây cơ sở dữ liệu");
  - the filter sits right under the header (it sat between the list and the tree, `DbView.tsx:274`).
- **Tabs:**
  - the 3px top border in the connection colour goes;
  - the selected tab is underlined (T03);
  - a PROD connection's tab shows "PROD" as text.
- **Empty states with an action:**
  - With no connection: "Chưa có kết nối" with "Thêm kết nối" (primary).
  - With nothing open: "Chọn một bảng ở cây bên trái" with "Mở SQL mới".
- **SQL editor (S-VI-1):**
  - keywords in `--foreground` at weight 600;
  - strings and numbers in `--muted-foreground`;
  - comments in `--meta-foreground`;
  - no cyan, orange, red or green in code.

**Execution plan (W2, 02/12/2026, branch base `050dbb27`).** Each slice runs test first, each RED before its code. Product code waits for the CEO's OK of this text and a START line. The mocks D7 and D8 win over DESIGN_SYSTEM.

**A. What the screen is today** (main `050dbb27`):
- Rail: `state/ui.ts:316` is `sidebarIsCollapsed = s.sidebarCollapsed || (s.sidebarNarrow && !s.sidebarPinnedOpen)`. Ctrl+B (`app/App.tsx:150`) calls `setSidebarCollapsed(!sidebarIsCollapsed(ui))`, which also sets `sidebarPinnedOpen` (`state/ui.ts:226`). The layout is a grid (`app/layout.css:13`, `.app.sidebar-collapsed { --railw: 60px }`), so an expanded sidebar pushes the content: nothing overlays.
- `features/db/DbView.tsx:272-282`: the side panel holds `.db-controls` (the connection list, then the filter input) and `.db-tree-scroll` with `DbTree`. `DbTree.tsx:273-277` draws the header "Cây cơ sở dữ liệu" with the refresh button.
- Tabs are `DbTabs` in the same file (`:345`). Each tab gets `style={connectionColor(connection)}` (`:33-35`, `:411`), which `db.css:67` turns into a 3 px top border; it shows the label, `EnvironmentTag` and the "Chỉ đọc" / red "GHI" badge. With no tab open the workspace prints one hint line, `db.choose` (`:452`). With no connection the view is the `main-empty` card (`:309`) around `ConnectionList`, which carries "Thêm kết nối PostgreSQL" and "Dán chuỗi kết nối".
- `ConnectionList.tsx`: heading "Kết nối" with "+" (`:79`); rows of two lines, name and `EnvironmentTag`, then the status line "Đã kết nối" (`:93`); a coloured dot from `PROJECT_COLORS` (`:91`, `db.css:9`). `EnvironmentTag` (`:13`) is a `badge` with an alert icon for PROD; it is also used by `ConnectionDialog.tsx:366` and three times in `DbQuery.tsx` (`:330`, `:404`, `:424`), so one change makes the tag text only everywhere.
- `db.css:26-29`: the tinted tags (`--diff-del-bg`, a staging mix, `--status-success-bg` for dev). `--status-success-bg` has no other user and `--status-success-border` has none at all (`styles/tokens.css:43-44` and `122-123`), so both tokens go.
- `editor/SqlEditor.tsx:40-41`: `sqlHighlight` is CodeMirror's `defaultHighlightStyle` with each colour mixed 42% into `--foreground`, so blue, red, green and orange token hues survive.
- The colour of a connection (`DbConnection.color`, one of `PROJECT_COLORS`, checked by `pgclient/connect.rs:161`) is drawn only by the dot and the tab border. After T19 the view draws it nowhere. The dialog's colour field (S-DB-1) is not touched.

**B. Contracts** (S-VI-13 keeps its five lines; the plan below adds the tab and the rail rule to its text):
- **Rail.** `sidebarIsCollapsed` becomes `s.sidebarCollapsed || ((s.sidebarNarrow || s.view === "db") && !s.sidebarPinnedOpen)`; its `Pick` type gains `view`. Ctrl+B in the database view pins the sidebar open exactly as it does in a narrow window (no new key), the grid pushes the panel to the right, and leaving the view gives back the choice the user had. `App.tsx` changes only if its test needs it.
- **Connection list.** Heading "KẾT NỐI" in the nav-heading style, "+" at the right. Rows are one line of 28 px: a status mark at the left, never by colour alone (CEO 01:25): connected = a filled dot in `--status-success`; not connected and unknown = a hollow dot; failed = the ✕ glyph of `StateGlyph` in `--destructive-text`; loading = the working glyph of `StateGlyph`. Then the name, then "PROD" or "STAGING" at the right as text. The words of today's status line move to the row's accessible description (`aria-describedby` on an `.sr-only` span) and to the tooltip; the button's accessible name stays the connection's name, which the tests and the focus code use. The selected row looks like a selected row of the sidebar. No coloured dot.
- **`EnvironmentTag`.** Text only: PROD in `--destructive-text`, STAGING in `--status-warning-text`, DEV and "none" draw nothing. No fill, no border, no icon. The `db-environment-*` class names stay for the tests; the three rules lose their background and the dev rule goes.
- **Tabs.** No connection colour and no top border (`connectionColor` goes); the selected tab is underlined in the accent as T03 defines it; the environment shows as text. The mode badge: open point 3.
- **Tree header.** The open connection's name, then the engine word, then the refresh button; the filter input sits right under it. The input moves from `.db-controls` into `DbTree`, which takes the filter value, its handler, its read-only flag and its ref as props; `db.tree` stays as the aria-label of the tree.
- **Empty states.** No connection: "Chưa có kết nối" with the primary "Thêm kết nối" (the paste action stays as the secondary). Nothing open: the database icon, "Chọn một bảng ở cây bên trái", "Hoặc mở một tab SQL để viết truy vấn trên {connection}." and the primary "Mở SQL mới", which calls the same `openQuery(current)` as the "+" of the tab strip and is disabled the same way while disconnected.
- **Editor.** A `HighlightStyle` of three greys: keywords `--foreground` at weight 600, strings and numbers `--muted-foreground`, comments `--meta-foreground`, everything else `--foreground`. It reuses the tags of `defaultHighlightStyle.specs`, found by their default colour, because `tags` live in `@lezer/highlight`, which ARCHITECTURE §1 does not list: no new dependency (AGENTS.md). A test pins the mapping, so a change of CodeMirror's palette fails it, and it also fails when any of the four expected tags (keyword, string, number, comment) is not found (CEO 01:25), so a palette change cannot silently drop a style.

**C. Slices, contracts and tests** (all RED first; the six names of the list below stay, three more are added):
1. **Rail** (`state/ui.ts`, `state/ui.test.ts`, `DbView.test.tsx` or the app test that mounts the view). `db_view_shows_app_sidebar_as_rail`: with `view` "db" and nothing pinned the predicate is true; pinned open it is false; Ctrl+B in the view pins it; going back to the chat gives the previous choice. The other callers of `sidebarIsCollapsed` (`sessionKeys.ts:50`, `Palette.tsx:132`, `DetailsPane.tsx:29`, `HostsSection.tsx`, `SetupGuideEntry.tsx`) are read for a change of meaning and each gets a line in the test or a note.
2. **Tags and the connection list** (`ConnectionList.tsx`, `db.css`, `ConnectionList.test.tsx`, `ConnectionDialog.test.tsx`, `DbQuery.test.tsx`). `env_tag_is_text_only`: PROD and STAGING are text with the two colours, no `.badge`, no icon, no fill; DEV and none render nothing; the same in the list, the query status line and the delete confirmation. `connection_row_is_one_line_with_status_dot`: 28 px, the dot's state and its accessible name for connected, not connected, failed and loading. `no_connection_colour_is_drawn`: no `.db-connection-dot`, no `--db-connection-color` on a tab, no 3 px top border in `db.css`. `DbView.test.tsx:509` and `:519` (the tab's `--db-connection-color`) are rewritten for this, not deleted.
3. **Tree header and filter** (`DbView.tsx`, `DbTree.tsx`, their tests). `tree_header_names_the_connection` (name and engine word, refresh button in the header) and `filter_sits_under_tree_header` (DOM order: header, filter, tree; the filter keeps its label, its read-only state while disconnected and the Ctrl+F style focus the tests use today).
4. **Empty states** (`DbView.tsx`, `db.css`, `DbView.test.tsx`). `empty_states_offer_an_action`: both states have their primary button; "Mở SQL mới" opens a query tab on the open connection and is disabled while disconnected.
5. **Editor** (`editor/SqlEditor.tsx`, a test beside it). `sql_highlight_uses_grey_tokens`: every colour of the exported style is one of the three greys; keywords weigh 600; the style carries no chromatic colour.
6. **Tokens and CSS** (`styles/tokens.css`, `db.css`). Remove `--status-success-bg` and `--status-success-border` only after `grep` finds no user; `a11y.test.tsx` and the token tests still pass; the whole vitest runs once before READY because shared tokens change.
7. **Words.** New keys in `ui/src/i18n/db/look19.{vi,en}.ts` (the folder is loaded by a glob). The glossary guard (`i18n.test.ts`) and the rule that no string names the reference app must pass.
8. **Checks before READY.** The changed test files, then `npm --prefix ui test -- src/features/db src/state src/app src/styles src/a11y.test.tsx`, `npm --prefix ui run typecheck`, and the whole vitest once for the tokens; all in granted windows.
9. **Pictures for the review.** The database screen with a connected connection (query open, the D7 view), with nothing open (D8), with no connection, and with a filtered tree; PROD, STAGING and a plain connection in the list; 1440×900 and 960×600, dark and light, vi and en. My own Vite on its own port with one headless Chromium, never port 1420.

**D. Files outside the T19 list, each with its reason for the commit message.** `ui/src/state/ui.test.ts` (the rail rule). `ui/src/features/db/DbQuery.tsx` and `ConnectionDialog.tsx` only if their tests need a line (they use `EnvironmentTag`, whose look changes in one place). `docs/product/SPEC.md`: S-VI-13 gains the tab and the rail rule, and S-DB-5 loses "a colour stripe" (`docs/product/SPEC.md:249`). `ui/src/ipc/preview.ts`: three preview-only scenarios for the pictures (`db-envs`, `db-loading`, `db-none`). `docs/design/DESIGN_SYSTEM.md`: the two removed tokens and the `--ok-soft` alias row. `ui/src/state/ui.test.ts` also holds the unit test of the rail rule.

**E. Known gaps and risks.**
- The engine version: `DbConnectionState` is `{ id, status }`; `server_version` exists only in `DbServerInfo`, which `dbConnectionTest(input)` returns (`ipc/api.ts:516`). So the tree header carries the engine word and no version. Accepted gap (CEO 01:25): the version D7 shows ("PostgreSQL 17") needs a later core task.
- After T19 nothing draws a connection's colour, while S-DB-1 still promises "one of 6 colours per connection" and the dialog still asks for it. Accepted gap for T19 (CEO 01:25): the field is not removed here. Removing it is a product choice that the CEO puts to the user in the morning (recommendation: remove it, since PROD and STAGING carry the warning and the approved mock draws no colour).
- Jsdom proves layout through classes and DOM order, not pixels: the 28 px rows, the underline and the greys are proved by the tests of the CSS text and by the pictures.
- Screen-reader and keyboard order of the new tree header are read from roles and names only.

**Rulings (CEO, 02/12/2026 01:25, on this text; "OK to build"):**
1. **Status:** the dot, never by colour alone: filled = connected, hollow = not connected or unknown, the ✕ glyph of `StateGlyph` in `--destructive-text` = failed, the working glyph = loading. The words stay in the accessible description and the tooltip. `connection_row_is_one_line_with_status_dot` checks the shape of each state, not only its class.
2. **Engine and version:** the engine word only. The version is an accepted gap (E).
3. **Tab mode badge:** "Chỉ đọc" and "GHI" stay, as text with no fill: S-DB-5's write warning wins over the mock.
4. **Connection colour:** an accepted gap for T19; the field is not removed here.
5. **Ctrl+B:** the existing push behaviour of the grid; D7 shows the rail in the view.
- **Editor:** accepted, on the condition now written in B (the test fails when a tag is missing). **Tokens:** removed only after the `grep`, as written in C6.
- **Slots:** code is written now with no job. One vitest file with one worker is the light exception, allowed only while no gate and no EXCLUSIVE slot is on the BOARD. The folder runs and the whole vitest of slice 8 need the CEO's SLOT line.

- [x] **Failing tests** (`// S-VI-13`):
  - `db_view_shows_app_sidebar_as_rail`;
  - `env_tag_is_text_only`;
  - `filter_sits_under_tree_header`;
  - `tree_header_names_the_connection`;
  - `empty_states_offer_an_action`;
  - `sql_highlight_uses_grey_tokens`.
- [x] **Verify:**
  - `npm --prefix ui test -- src/features/db src/state/ui.test.ts`
  - `npm run check`

**Benchmark:**
- DataGrip and TablePlus: one explorer column, red only for production, muted editor themes.
- Beekeeper Studio: the empty state offers "New connection".

> VERIFIED NOTE (W2; CEO R1 APPROVED 02/12 03:50 at `fc3118f0`, no required change; review `work/reviews/m20-t19-review-r1.md`; product `fc3118f0`):
> - Every slice was RED for the stated reason before its code, one file at a time against the ORIGINAL product files of `050dbb27` (put back by a script afterwards; 0 paths differed): `state/ui.test.ts` 1 of 10 failed (`db_view_shows_app_sidebar_as_rail: the rule of sidebarIsCollapsed`); `ConnectionList.test.tsx` 3 of 14 (`env_tag_is_text_only` and both `connection_row_is_one_line_with_status_dot` tests); `DbView.test.tsx` 9 of 38 (both rail tests, `tree_header_names_the_connection`, `filter_sits_under_tree_header`, both `empty_states_offer_an_action` tests, `no_connection_colour_is_drawn`, `selected_tab_is_underlined_and_the_mode_is_text`, and the old tab-colour test, which was rewritten); `editor/sqlHighlight.test.ts` 2 of 2 (`greySqlStyle` did not exist). All are GREEN now: 10/10, 14/14, 38/38 and 2/2.
> - UI window (02/12 03:29-03:48, main `51bdcf0a` merged first): the first GREEN run found two defects of mine, both fixed before the REVIEW. The failure message of `sql_highlight_uses_grey_tokens` stringified a style whose `tag` is circular, so it threw instead of reporting; and the pictures showed every connection row outlined (ghost buttons carry the field border) with the selected row no different (CSS: a transparent border, and the selected row takes the sidebar fill, weight 600 and the 2 px bar; two assertions added). The folders `src/features/db src/state src/app src/styles src/features/sidebar src/i18n src/a11y.test.tsx` with `--maxWorkers=2`: 81 files, 873 of 874 tests (the one failure was the message above; 2/2 alone after the fix); `src/styles` 72/72 after the last CSS change. `npm --prefix ui run typecheck` 0. 40 pictures in `agent-console-files/screenshots/2026-12-02/M20-T19/` (the screen with nothing open, a query open, the filter typed, no connection, and the status still being read; vi and en, dark and light, 1440x900 and 960x600) with page overflow 0 and console errors 0. The whole vitest and `npm run check` are the FAST gate's, as ordered: T19 touches `ui/` and `docs/` only.
> - No decision was vetoed: the status words are the row's accessible description and tooltip while its name stays the connection's name; "Mở SQL mới" calls the same `openQuery` as the tab strip's "+" and waits while the connection is not connected; the reconnect notice keeps the tree header and the filter; `db.choose` is shortened in place; the editor's bracket and search match outlines use `--control-border`; `greySqlStyle` finds its roles by CodeMirror's default colours and its test fails when a role is missing.
> - **Accepted gaps and follow-ups:**
>   - The server version in the tree header (D7's "PostgreSQL 17"): `DbConnectionState` is `{ id, status }` and only `dbConnectionTest` returns a version, so it needs a later core task. The header shows the engine word.
>   - A connection's colour is drawn nowhere now, while S-DB-1 still promises "one of 6 colours" and the connection dialog still asks for it. The field is not removed here; the CEO asks the user in the morning whether it goes.
>   - Not proved by jsdom: pixels (the 28 px rows, the underline and the greys stand on the CSS-text tests and the pictures), and the screen-reader order of the new header and the row description (read from roles and names only).
> - `docs/product/TRACEABILITY.md`: S-VI-13 and S-VI-1 leave "Accepted gaps", because their stated reason was T19 alone and T19's tests now cite them.

---

### Task M20-T22 (U+R): Subagents as one compact group

> Asked by the user on 30/11/2026, from the reference app's "Kicked off 4 subagents" panel. Option A: Claude now, before the
> release; Codex subagents in M23-T01, right after it. Today four parallel subagents are four large cards that fill
> the chat (capture: `agent-console-files/screenshots/30-11/subagents/`).

**Files:**
- Rust:
  - `crates/ac-core/src/agents/event.rs`: `TaskUsage` and three optional fields;
  - `crates/ac-core/src/agents/claude.rs`: maps them;
  - the generated `ui/src/bindings/` (`AgentEvent.ts`, `TaskUsage.ts`);
  - `docs/architecture/PROTOCOLS.md`: the Subagents section names the mapped fields.
- Chat (`ui/src/features/chat/`):
  - `group.ts`: new `TaskBlock` fields and `foldSubagentRuns`;
  - `TaskGroup.tsx` (new);
  - `TaskCard.tsx`: time and tokens in its head;
  - `Transcript.tsx`: renders the folded rows;
  - `chat.css`.
- FakeApi `ui/src/ipc/fake.ts`: a demo with three parallel subagents.
- Their tests.
- New strings: `ui/src/i18n/settings/look22.{vi,en}.ts`.

**Depends:** T07, which changes `group.ts`, `TaskCard.tsx`, `Transcript.tsx` and `chat.css` first; reuse its
duration formatter. Keep M16's transcript performance tests, M21-T07a's `streaming_reparses_only_the_last_block` and
every S-CH-12 test green.

**Interfaces (S-VI-15):**
- **Rust (`event.rs`):**
  ```rust
  #[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
  pub struct TaskUsage { pub total_tokens: Option<u64>, pub tool_uses: Option<u64>, pub duration_ms: Option<u64> }
  ```
  - `TaskProgress` gains `usage: Option<TaskUsage>` and `last_tool: Option<String>`.
  - `TaskFinished` gains `usage: Option<TaskUsage>`.
  - `TaskStep` gains `model: Option<String>`.
  - Each new field has `#[serde(default)]` and `#[ts(optional = nullable)]`, like `run_id`. Old transcript rows
    without them load unchanged; no migration.
- **Claude adapter (`claude.rs`):**
  - `system/task_progress`: `usage` from `usage {total_tokens, tool_uses, duration_ms}`; `last_tool` from
    `last_tool_name`.
  - `system/task_notification`: `usage` from its `usage`.
  - A subagent's `assistant` message (`parent_tool_use_id` set): every `TaskStep` it emits carries its
    `message.model` (the recording has `claude-haiku-5-5`).
- **`group.ts`:**
  - `TaskBlock` gains:
    - `usage: TaskUsage | null`: the newest from progress or finish;
    - `tool: string | null`: the newest `last_tool`, else the tool of the newest step; null once the task ends;
    - `model: string | null`: from its steps;
    - `startedAt: string`: the `at` of its tool row;
    - `endedAt: string | null`: the `at` of its `task_finished`.
  - `export type TaskGroupBlock = { kind: "task-group"; tasks: TaskBlock[] };`
  - `export function foldSubagentRuns(blocks: Block[]): Block[]`:
    - folds two or more adjacent subagent task blocks into one `TaskGroupBlock`;
    - a background command is not a subagent (the rule in `TaskCard.tsx`);
    - it runs after `groupIncremental`, not inside it, so the incremental cache is unchanged;
    - a block that is not folded keeps its identity, and a group keeps its identity while its tasks do.
  - The group's row key is its first task's key. Its newest seq, for the "Mới" line, is the newest of its tasks.
- **`TaskGroup.tsx`:**
  - **Header**, a button with `aria-expanded`:
    - "Đã giao 4 agent phụ · 4 đang chạy · 31 giây · 237,7k token" / "Started 4 subagents · 4 running · 31 s ·
      237.7k tokens";
    - once none runs, the running part becomes the counts that apply, as "3 xong · 1 lỗi";
    - the time runs from the first start to the last end, live while one runs;
    - a missing number drops its part.
  - **Rows:** expanded by default. Each task is one 32px row:
    - its `StateGlyph`;
    - the description, with an ellipsis and the full text in a tooltip;
    - the model chip: "Haiku 5.5" from `claude-haiku-5-5`; an unknown id stays as it is;
    - the tool it is using while it runs, in mono;
    - on the right, "đang chạy · 68,3k token".
  - A row is a button with `aria-expanded`. It opens that task's `TaskCard` under it. Enter and Space work, and focus
    stays on the row.
  - `export function modelShortName(id: string): string`.
  - `export function formatTokens(n: number, language: UiLanguage): string`: under 1 000 as is; then "68,3k" /
    "68.3k"; then "1,2M" / "1.2M".
- **`TaskCard.tsx`:** a single subagent keeps its card; its head adds "· 31 giây · 68,3k token" when known.
- **Strings (`look22`):**

| Key | vi | en |
|---|---|---|
| `chat.taskGroup.header` | Đã giao {count} agent phụ | Started {count} subagents |
| `chat.taskGroup.running` | {count} đang chạy | {count} running |
| `chat.taskGroup.done` | {count} xong | {count} done |
| `chat.taskGroup.failed` | {count} lỗi | {count} failed |
| `chat.taskGroup.stopped` | {count} đã dừng | {count} stopped |
| `chat.taskGroup.tokens` | {tokens} token | {tokens} tokens |

- **FakeApi:** a message with "subagents" in it, sent to a Claude session, runs three parallel subagents with usage,
  `last_tool` and a model, so the fake UI and the screenshots show a group.

- [x] **Failing tests** (`// S-VI-15`, `// S-CH-12`):
  - Rust:
    - `claude_task_progress_maps_usage_and_last_tool`;
    - `claude_task_notification_maps_usage`;
    - `claude_subagent_step_carries_model`;
    - `old_task_rows_without_usage_still_load`.
  - UI:
    - `fold_groups_two_or_more_adjacent_subagents`;
    - `fold_leaves_background_commands_and_single_subagents`;
    - `fold_keeps_identity_of_unchanged_blocks`;
    - `group_header_counts_running_time_and_tokens`;
    - `group_header_drops_missing_numbers`;
    - `row_shows_model_tool_and_tokens`;
    - `row_opens_its_card_with_keyboard`;
    - `format_tokens_vi_and_en`;
    - `model_short_name`.
- [x] **Verify:**
  - `cargo test -p ac-core --all-features claude_task`, then `export_bindings`
  - `npm --prefix ui test -- src/features/chat`
  - `npm run check`
  - Screenshots:
    - the fake group, while running and when done, and a single card;
    - light and dark, vi and en, 1440×900 and 960×600, plus forced colours;
    - next to today's capture.

**Benchmark:** the reference app's subagent panel has one header with the count, running, time and tokens, and one row per
subagent with its model, current tool and tokens. Claude Code lists its tasks the same way. Here a row also opens the
full card with its steps.

> VERIFIED NOTE (M20C, 01/12/2026): product `12ba5fee`, CEO R1 review `work/ceo-phong-cach/m20-t22-review-r1.md`; all grouping, mapping, identity, accessibility, CSS and extra paths approved, with formatter fixes `b0b197d4` (F1/N1) and `ab51ed4a` (F1b, major-only dated ids). Actual Rust RED had 4 expected assertion failures/1 baseline PASS; GREEN Claude adapter 55 PASS, generated bindings 290 PASS, fmt and all integration-test compilation PASS. Final focused UI: 47 files/607 tests PASS (123.55s), typecheck 0, preserving M16/M21 performance and S-CH-12 stop/reload guards. Review fixes each had inspected assertion RED before code; final TaskGroup 8 PASS (1.76s) and typecheck 0 after integrating main `6eadd289` in `08157440`. TRACE generator/check: all 323 requirements covered or accepted. Final full Rust/UI merge gate belongs to CEO, pending here; these ticks record the authorized pre-gate closure, not a full-gate PASS claim. All 48 final font-ready FakeApi photos personally reviewed: running/done/single, 1440/960, vi/en, dark/light and forced colours; 32px rows, keyboard focus, no overflow, covered rows or JS errors. Three code/copy/UX self-reviews and raw evidence in `work/m20c/t22-dev.md`; failed capture harness attempts are explicitly excluded. S-CH-12 now opens the initially closed stopped/completed rows and retains progress, exact summary, no-spinner and exit/reload assertions. Extra paths: TurnReceipt extracts the existing duration formatter; team/hooks.rs, team_hooks.rs and ledger_draft.rs supply None for new optional constructor fields. Canonical ts-rs AgentEvent whitespace is retained (baseline/current both 3 trailing-space lines); authored diff check is clean. Codex grouping remains M23-T01. Native app, real CLIs, WSL/SSH, IME and screen-reader speech were not run; forced colours are browser emulation. No new dependency.


> R2 VERIFIED NOTE (01/12/2026): product fix `b5b12802` follows the actual CEO gate RED (1729 PASS/1 FAIL): the existing TaskStep JSON round-trip now expects `model: null`, preserving all three tool/ok cases and tag/snake_case checks. Full verification after the fix: `cargo test --workspace --all-features --no-fail-fast`, 81 result blocks/2589 PASS/0 FAIL/32 ignored, using CEO-authorized debug-info-free profiles and explicit Git sh PATH; fresh typecheck 0; full UI 316/316 tracked files, 3851/3851 tests PASS (449.97s), 0 unhandled errors; TRACE 323 and diff check clean. The first broad UI run exposed two integration guards: metadata now uses the existing `overflow-x: clip`/`min-width: 0` pattern to preserve Vietnamese marks; required extra path `ui/src/features/background/surfaces.ts` registers `.task-group` as opaque beside `.task-card`. Both guards remain unchanged; focused recovery 22 PASS. Failed/resource-aborted attempts are retained separately in `work/m20c/t22-dev.md` and are not counted as PASS; final logs are `t22-r2-full-rust3.log`, `t22-r2-typecheck2.log` and `t22-r2-full-ui2.log`. The 48 approved images precede these two minimal UI fixes; row sizing and copy are unchanged, and no new capture is claimed. CEO full merge gate is still pending.
---

### Task M20-T24 (R+U): Exact state for Claude terminal sessions on WSL, SSH and Docker

> NOTE (03/12/2026, CEO decision; the user delegated the choice): T24 moves to M23 and ships right after 0.3.0, so
> M20-T21 no longer waits for it. Step 0 still needs the user's OK to run on their WSL distro. The text below stays the plan.

> Added 30/11/2026. The user works in WSL ("tôi phải làm dự án trên wsl á có thể ưu tiên không?"); the CEO put this
> task before the first release. SSH and Docker sessions get the same: they run in the same app tmux and reach the app
> through the same terminal stream.
>
> It also takes the tmux and pane-script part of the terminal redesign (draft 2, moved from T10), because it owns
> `sessions/terminal.rs`: RGB colour, `COLORTERM`, and blank rows so the agent starts on the bottom row.

**Files:**
- Core:
  - `crates/ac-core/src/sessions/terminal.rs`: the hook settings, the tmux options, the pane script (`NATIVE_EXEC`),
    the remote start words, the tracker and the guessed flag;
  - `crates/ac-core/src/model.rs` (`Session.state_guessed`) and the regenerated `ui/src/bindings/Session.ts`;
  - the `Session { … }` literals the compiler names. List them in the NOTE.
- Live test: `crates/ac-core/tests/live_agents.rs` (one `#[ignore]` test).
- Protocol:
  - `fixtures/protocol/remote/claude-hooks-wsl.txt` (new, from step 0);
  - `docs/architecture/PROTOCOLS.md`: the Claude form of `OSC 7501`, in "Terminal team".
- UI:
  - `ui/src/features/chat/ChatHeader.tsx` and new `ChatHeader.look24.test.tsx`;
  - `ui/src/features/sidebar/SessionCard.tsx` (the card tooltip, one line) and new `SessionCard.look24.test.tsx`.
- Strings: `ui/src/i18n/settings/look24.{vi,en}.ts`.

**Depends:**
- T09 (`ChatHeader.tsx` and the header's "Cần bạn · đã chờ" text).
- The step-0 NOTE.
  - Step 0 runs on the user's own distro, so the CEO runs it with the user's OK. An agent never runs `wsl.exe` on
    its own.
  - Until that NOTE exists, lane C takes T13.
- No file in common with T08, T10, T11, T12, T13, T22 or T23.

**Flags:** the CEO reviews this task.
1. Every Claude terminal session on a WSL, SSH or Docker host gets one more argument, and every app tmux more
   options. A mistake here stops all of them from starting, so step 0 proves both on a real distro first.
2. Any program in the pane can print an `OSC 7501` state, as it already can for Codex (`terminal.rs:1136-1139`).
   - The effect is limited to that one session's state and notice.
   - The signal never answers a permission.
3. `allow-passthrough on` lets a program in the pane send escape sequences past tmux to xterm.js. The review checks
   that xterm.js and the link rules stay the boundary: S-TM-4 opens http(s) links only, and T11 opens files only.

- [ ] **Step 0 (spike, before any test; the CEO, with the user's OK).** Inside a Termplex WSL terminal session on the
  user's distro:
  1. Record `tmux -V` and `claude --version` in the NOTE.
  2. Start `claude --settings '<claude_state_settings()>'` by hand in the app's tmux. Send a prompt that needs a Bash
     permission, then press Esc.
  3. In the fixture, record the `ESC ] 7501;… BEL` strings the app's PTY reader received, in order:
     - SessionStart → `idle`;
     - UserPromptSubmit → `working`;
     - PermissionRequest → `blocked:kind=permission`.
  4. Check with `/hooks` that the user's own hooks still run next to these.
  5. Also check the moved draft-2 items:
     - `echo $COLORTERM` prints `truecolor`;
     - `tmux -L ac-<id> show -s terminal-features` lists RGB;
     - a new session's input box is on the bottom row.
  6. If inline JSON is refused, `/dev/tty` cannot be written from a hook, or nothing arrives, write `> BLOCKED:` with
     the evidence. Do not switch to interop or TCP.

**Interfaces (S-TM-6; amends S-GL-7, S-TEAM-13, S-UB-12):**
```rust
/// The `--settings` JSON of a Claude terminal session in the app's tmux (S-TM-6). Five hooks; each writes one
/// `OSC 7501` state with `app=claude` to `/dev/tty`, wrapped for tmux passthrough
/// (`ESC P tmux; ESC ESC ] 7501;<payload> BEL ESC \`):
///   SessionStart (matcher `startup|resume|clear`) → `state=idle`
///   UserPromptSubmit                              → `state=working`
///   PreToolUse (matcher `AskUserQuestion`)        → `state=blocked:kind=question`
///   PermissionRequest                             → `state=blocked:kind=permission`
///   Stop                                          → `state=done`
/// Each command (timeout 5):
///   awk -v 'f=%cPtmux;%c%c]7501;state=<state>:app=claude%c%c%c' 'BEGIN{printf f,27,27,27,7,27,92}' 2>/dev/null >/dev/tty; exit 0
/// App-owned constants only: no payload, no user text, no `"` and no `\`, so the JSON needs no escape and the remote
/// command line carries it as one word; the JSON ends in `}`, never `;` (tmux reads a trailing `;` as a separator).
/// `exit 0` always: a failed redirection makes `sh` exit 2, and exit 2 from these hooks blocks Claude. PermissionRequest
/// prints nothing, so Claude shows its own dialog as before.
pub(crate) fn claude_state_settings() -> String;
```
- **Start:** the remote New words (`terminal.rs:448-465`) for Claude become
  `claude --settings <claude_state_settings()> [--resume <id>]`. Codex and Blank are unchanged, and so are sessions on
  this computer.
- **tmux options:**
  - `TMUX_NEW_OPTIONS` (`terminal.rs:286`) and the Attach words (`terminal.rs:470`) both gain
    `set-option -gq allow-passthrough on ;`. Attach gets it too, so that a tmux started before this task is upgraded
    on reconnect. The `-q` matters: tmux 3.2a has no such option and must not fail the command list.
  - `TMUX_NEW_OPTIONS` also gains `set-option -saq terminal-features ",*:RGB" ;`, quiet for the same reason.
- **Pane script** (`NATIVE_EXEC`, `terminal.rs:404`; it stays fixed text, with no user text and no backslash, because
  ssh refuses one):
  - It starts with `COLORTERM=truecolor; export COLORTERM; `.
  - Right before its final `exec "$f" "$@"`, add
    `[ "$tool" = tmux ] || { i=0; while [ $i -lt 120 ]; do echo; i=$((i+1)); done; };`. A shell (the `shell)` case)
    and the tmux client are not filled.
  - Add the comment `// ponytail: 120 rows covers a 4K screen at 20px rows; the pane is 80×24 when created detached
    and tmux pulls blank rows back from history when it grows, so the agent starts on the bottom row. Cost: blank rows
    at the top of the scrollback.`
- **Tracker:** `ActivityTracker::for_session(agent, worker, in_tmux: bool)` reads `OSC 7501` when
  `agent == Codex || (agent == Claude && in_tmux)`.
  - Claude's states go the Codex way: `StateInput::Codex(..)` and the existing rules in state.rs. There is no new
    state rule.
  - Add `// ponytail: CodexOsc also carries Claude's hook states; rename when a third agent needs it.`
- **Back to guessing:** `ActivityTracker::on_user_input(&mut self)`. Call it when the user's keys reach that PTY.
  - It acts only for a Claude tracker in tmux with no worker, and only when the last signal was `working` or
    `blocked`.
  - It makes the tracker guess again until the next signal: busy while bytes flow, waiting after `IDLE_AFTER`.
  - Why: Claude sends no hook when the user answers a permission or a question, or stops a turn with Esc.
- **Model:** add `Session.state_guessed: bool` with `#[serde(default, skip_serializing_if = "std::ops::Not::not")]`
  and `#[ts(optional)]`.
  - It is true while a terminal session's state is guessed: `worker.is_none() && !osc_leads()`. That includes
    Claude terminal sessions on this computer. Chat sessions and team workers are never guessed.
  - It is never stored. It is sent with the update that carries `state`.
- **Header and card:** while `state_guessed` is true, the state glyph's tooltip in the header and the card's
  tooltip add " · " + `t("settings.look24.stateGuessed")`. "◆ Cần bạn · đã chờ m:ss" counts from the state change the
  hook caused.
- **Edge cases:**
  - No signal ever comes (an old Claude, no `/dev/tty`, no `awk`, or the user's own nested tmux without
    passthrough): the state stays guessed, with the tooltip, as today.
  - After a reconnect or an app restart, states printed while detached are lost. The state is guessed until the next
    signal.
  - Two permission requests in parallel give one `blocked`.
- **Not in this task:**
  - Exact state for Claude terminal sessions on this computer: they stay guessed and show the tooltip. A later spike
    of about 30 minutes is possible if the user wants it.
  - Codex terminal sessions on a remote host: tmux drops Codex's unwrapped `OSC 7501` (believed), so they stay
    guessed.

- [ ] **Failing tests:**
  - Tagged `// S-TM-6`:
    - `claude_state_settings_has_five_hooks`: events, matchers, states, timeout 5.
    - `claude_state_hook_commands_are_safe`:
      - each command has no `"` and no `\`, has `2>/dev/null >/dev/tty`, and ends in `; exit 0`;
      - the JSON parses and does not end in `;`.
    - `remote_claude_start_passes_state_settings`: WSL, SSH and Docker, with and without `--resume`. Codex, Blank and
      a local Claude are unchanged. Also tagged `// S-TEAM-13`.
    - `recorded_claude_hook_bytes_drive_state`: the step-0 fixture through the tracker gives Starting → WaitingInput
      → Working → NeedsPermission, with no Idle from 2 s of quiet while the hooks lead.
    - `local_claude_ignores_osc_7501`.
    - `key_after_blocked_returns_to_guessing`:
      - blocked, a key, then output → Working;
      - 2 s of quiet → WaitingInput;
      - the next signal leads again.
    - `key_while_waiting_keeps_the_signal`: after `done`, typing does not turn guessing back on.
    - `state_guessed_follows_the_signal`:
      - true at start, false after the first signal, and true again after a key that ends `blocked`;
      - never true for a chat session.
  - Tagged `// S-GL-7` (UI):
    - `ChatHeader.look24.test.tsx`: `guessed_state_has_tooltip`, `exact_state_has_no_guess_tooltip` and
      `need_timer_counts_from_the_state_change`;
    - `SessionCard.look24.test.tsx`: `card_tooltip_says_guessed`.
  - Tagged `// S-UB-12`:
    - `tmux_options_allow_passthrough_quietly`: `-gq` in both the New options and the Attach words;
    - `new_tmux_turns_on_rgb_and_truecolor`;
    - `agent_pane_starts_below_blank_rows`:
      - the fill comes after the `shell)` exec and before `exec "$f"`;
      - it is guarded by `[ "$tool" = tmux ] ||`;
      - `!NATIVE_EXEC.contains('\\')`.
  - A live test, run only with `AC_LIVE=1` and `AC_LIVE_WSL_DISTRO`, and `#[ignore]`: `live_wsl_claude_hook_state`.
    - It runs a Claude session on the distro with the model `AC_LIVE_CLAUDE_MODEL`.
    - `state_guessed` is false after the start.
    - A prompt that needs a Bash permission reaches NeedsPermission (a guessed state never does).
    - Esc leads to WaitingInput.
  - In the T24 commit, delete the `- S-TM-6:` line under "Accepted gaps", then regenerate the table.
- [ ] **Verify:**
  - `cargo test -p ac-core --all-features sessions::terminal::`
  - `cargo test -p ac-core --all-features export_bindings`
  - `npm --prefix ui test -- src/features/chat/ChatHeader src/features/sidebar/SessionCard`
  - `npm run check`
  - With the user's OK, the CEO runs the live test (it costs tokens) and records the result in the NOTE:
    `$env:AC_LIVE='1'; $env:AC_LIVE_WSL_DISTRO='<distro>'; cargo test -p ac-core --all-features --test live_agents live_wsl_claude_hook_state -- --ignored --nocapture`

**Benchmark:**
- The reference app and cmux show a Claude session's state from its hooks, on the local machine (believed).
- Here a Claude session in WSL or over SSH says "Cần bạn" the moment its permission dialog opens, through the
  terminal itself, with no port to open.
- A guessed state says that it is guessed.

**Strings** (`ui/src/i18n/settings/look24.{vi,en}.ts`):

| key | vi | en |
|---|---|---|
| `settings.look24.stateGuessed` | đoán theo chữ terminal in ra | guessed from terminal output |

### Task M20-T27 (U+R): The title bar becomes the session tab strip (phase 1 of "work like the reference")

> USER ORDER (CEO 01/12 21:35, corrected 21:50; owner W3; after T26, before T19). The user: "make it like the reference, but ours is Rust and faster", and "also the other things like the reference, not only what I listed". The reference is another app: take its behaviour and its look, never its name or code, and keep its pictures out of the repo. The CEO reviews this text before any code.
>
> What the correction changes against the first draft:
> - The tab behaviour (close, restore, keys) follows the reference, not defaults.
> - The right side of the bar keeps only the window controls.
> - State that must survive a restart lives in `ac-core`, through the Api, with a FakeApi in the same task; the page's storage is not used.
> - The strip must not re-render on every agent event.

**Goal (phase 1):** the sessions you opened are tabs in the title bar, with the reference's close and restore behaviour. The rest of the reference model is mapped below and listed as later phases; none of it is built here.
**Depends:** T26 and T12 MERGED first (T26 and this task both edit `App.tsx`; T12 owns the Split view). The identity mocks (D1–D8, B3, B4) still show the old bar. This task is a user order after them, so T21 compares the title bar with the reference picture and everything else with the mocks.
**Architecture:** a small `open_tabs` table in `ac-core` with two Api calls; one UI store that mirrors it; one strip in the title bar. Close reuses the Sleep flow that exists (S-SE-10). No dependency, no new setting.

#### The reference model, mapped onto ours

| Reference | Ours today | In this task |
|---|---|---|
| The **worktree** is the sidebar unit. **Each worktree owns its tabs** and its pane layout; switching worktree swaps them. | The **session** is the sidebar unit: one agent in one worktree (the Create dialog makes the worktree). | **Tab = session.** The strip lists the sessions you opened, from every project. |
| A **tab holds one thing**: an agent or plain terminal, a diff, an editor file, a browser, a PR. | A session is a chat or a terminal. Diffs and files replace the chat (`useUi.viewer`). No browser or PR. | Session tabs only. |
| **Tab groups**; drag a tab to a pane edge to split; boundaries are saved per worktree. | The Split view (T12) shows sessions side by side by state; the user arranges nothing. | Later (phase 4). |
| **Closing a terminal tab ends the terminal and removes its saved history.** A running one asks first, offers "Sleep instead", and has "Don't ask again". | **Sleep** ends the agent process; the worktree and the transcript stay (S-CH-1). It asks first for a turn in flight, behind Settings › Chung "Cho ngủ agent đang chạy" (`general.confirm_close_running`: ask before putting an agent to sleep in the middle of a turn, S-SE-10). The core saves no scrollback across a restart today. | **× = Sleep, then the tab goes**, through the same flow and the same switch. A transcript is never removed. |
| **Every launch restores** the open worktrees, tabs and splits, the focused tab and the scrollback. **Agents keep running across a quit**: a background daemon owns the PTYs. | Restart recovery re-launches agents and resumes their transcript (S-UB-4). Nothing remembers which sessions were open or which one was focused. | **Tabs, their order and the focused tab are saved in `ac-core` and restored.** Splits, scrollback and the background host are later (phases 4 to 6). |
| Next / previous tab **Ctrl+Shift+] / [**; same type **Ctrl+Alt+] / [**; **Ctrl+Tab = previous recent tab**. | Ctrl+Tab and Ctrl+Shift+Tab leave a terminal (S-GL-6). | The first and the third. "Same type" waits for tab types. |
| The bar: logo, ··· menu, sidebar toggle, back / forward, tabs, "+", Command, panel toggle, window controls. | Logo and name, search pill, needs pill, Settings, window controls. | Logo, tabs, "+", Command, window controls. The user wants the window controls alone on the right: the needs-you queue stays in the status bar (`<NeedsQueue trigger="ledger" />`) and Settings in the sidebar's footer, both already there. |
| Agent tabs show a state glyph (spinner, amber question mark, green or red dot, grey dot) and unread. | `StateGlyph` with `statusVisual(session)` on cards. | The same glyph on the tab; an unread session's title is bold. |
| A colour bar marks the focused tab. | The selected row is marked with the accent (DESIGN). | A 2 px accent bar under the selected tab. |

#### Later phases (a new milestone; sizes in tasks of about a day; the CEO and the user settle the order)

| # | Phase | Size | Notes |
|---|---|---|---|
| 1 | **Session tab strip** (this task) | M–L | Rust table + Api + FakeApi; strip; close = Sleep; restore of tabs and focus; the tab keys and the recent-tab order. |
| 2 | **Bar and tab details** | M | Back / forward between visited sessions; ··· menu; sidebar toggle in the bar; tab context menu; pin; drag to reorder; the "+" omnibox that searches open tabs, files and agents. |
| 3 | **Several tabs per session** (W4's R7a) | M–L | A session owns a list of tabs of four kinds: agent (chat or terminal), shell terminal, diff, file viewer. The diff and file viewers become tabs and replace `useUi.viewer`. "+" offers a new terminal, a new agent per kind, and shells; the strip shows the open session's tabs; the "same type" keys (Ctrl Alt ] / [). `open_tabs` becomes `(session_id, tab_id, kind)`. No browser tab: the SPEC has none, so only if the user asks. |
| 4 | **Panes and splits** (R7b) | L | Drag a tab to the right edge for left / right, to the bottom edge for top / bottom; nested splits; ratios saved per session in `ac-core`. |
| 5 | **Layout and scrollback restore** (R7c) | M | The layout tree in SQLite through the Api (with a FakeApi). Scrollback is a size-capped file per terminal, written by the core on a timer and at quit (the backlog is memory-only today); closing a terminal removes its file, as the reference does. |
| 6 | **Agents keep running after a quit** (R8) | L | A host process from the same executable owns the PTYs and the chat agents over a named pipe; "Quit completely" stops everything. It needs the user's decision, because it reverses M16's quit, and it comes after phase 5 so tabs reattach. |

Order of dependence: 3 → 4 → 5 → 6. Phase 2 is independent. Phases 2 and 3 make the strip as rich as the reference's; 5 and 6 make "restore" complete. The same list sits in W4's milestone plan as R7a–R7c and R8, which adds the Rust detail.

#### Phase 1: what is built

**What is there today (read in code)**
- `app/TitleBar.tsx` and `titlebar.css`: a grid `1fr minmax(0, 460px) 1fr`, 40 px, `data-tauri-drag-region="deep"`: logo and name, the search pill (`.gsearch`, a literal "Ctrl+K"), `NeedsQueue`, Settings, `WindowControls`. The Settings screen hides the whole bar.
- `useUi.currentSessionId` is the one open session (null shows `ShellEmpty`, the home screen). Every way to open a session ends in `useUi.openSession(id)` (sidebar card and menu, palette and session search, needs queue, Split view, team view, Details links, Database "ask an agent", Create dialog, toasts through `open-session`, Alt+1…9, Ctrl+Shift+↑/↓). The only other writer is `state/wire.ts`, which clears it on `session-removed`. One hook in `openSession` and one in `session-removed` cover every path.
- The Sleep flow: `sessionSleep`, `CAN_SLEEP`, `BUSY = starting | working | needs_permission`, the shared `SleepConfirm` modal, the lead-with-workers question (S-TEAM-9), and `general.confirm_close_running`. The sidebar menu and the chat header both use them.
- Pieces of a tab that exist: `StateGlyph` + `statusVisual`, `Icon` (`claude`, `codex`, `terminal`, `x`, `plus`), `Tooltip`, `Session.title`, `agent` (`claude | codex | blank`), `unread`.
- Migrations end at `0026`; `PRAGMA foreign_keys = ON` is set, so `ON DELETE CASCADE` works.

**Behaviour**
1. **The bar:** 40 px, a flex row, one drag region: the logo glyph only (the name stays in the window title) | the strip | "+" | the Command button | empty space (still drags) | the window controls. Settings still hides the bar.
2. **A tab is an open session.** Left to right: the state glyph in its state colour, the agent icon (`claude`, `codex`; `terminal` for a plain terminal), the title (one line, ellipsis; bold while the session is unread), and × on the selected tab, on hover and on keyboard focus. Tooltip: the full title. 120–220 px wide, 1 px separators. The selected tab is filled with `--background` over the bar's bottom border and carries a 2 px `--selection-mark` bar; the others use `--muted-foreground`, hover `--hover-fill`.
3. **Opening.** Every `openSession(id)` adds the tab at the end when it is not there, selects it and makes it the focused tab; an open one is only selected. A tab is *selected* only while `view === "chat"` and it is the current session. On the Split view or Database no tab is selected, and a click on any tab returns to that session's chat.
4. **Closing = Sleep (D2).** × (a pointer-only span), middle-click, Delete on a focused tab and the palette action "Đóng tab" all run one function:
   - a session that `CAN_SLEEP` goes through the existing flow: `general.confirm_close_running` and `BUSY` ask with `SleepConfirm`; a lead with running workers asks about them; an idle agent sleeps at once; `sessionSleep` runs; the tab goes when it succeeded (cancelled or failed: the tab stays, the failure is toasted as today);
   - any other state (starting, asleep, exited, failed, done, disconnected) has no process to end, so the tab just goes.
   - Closing the selected tab selects its right neighbour, else the left one, else shows the home screen. The session stays in the sidebar, asleep and resumable with Wake. A transcript is never removed.
   - Deleting a session (`session-removed`, also once per session of a removed project) removes its tab; when it was the current session the home screen shows, as today.
5. **Restore.** `open_tabs` and the focused tab are written to `ac-core` on every change and read before the app is ready; `tabs_get` returns only tabs whose session exists. Once the sessions are loaded the focused tab is opened, as the reference "opens to the same view you closed". No scrollback or process is restored here: restart recovery brings the agents back as today (D3).
6. **Many tabs** shrink from 220 to 120 px, then the strip scrolls sideways (no scrollbar; the wheel over the strip scrolls it; Ctrl + wheel stays T26's), and the selected tab is kept in view.
7. **"+"** is today's Create flow, what Ctrl N does. **"Lệnh" / "Command"** opens today's palette; the search field goes. The button shows today's literal "Ctrl+K" hint from 1100 px up; its tooltip names the key. (S-UX-8's live-binding rule is already unmet by this hint, the palette footer and Create; this task does not widen that gap.)
8. **Dragging.** The header keeps `data-tauri-drag-region="deep"`. Tabs and buttons are `<button>`s, which Tauri's drag script skips; the tablist, the gaps and the empty space are handles, and a double-click there maximizes, as today. A middle press on a tab is `preventDefault`ed (no autoscroll).
9. **Split view (T12).** Tabs are the sessions you opened; the Split view is a screen, like Database. It never adds or removes a tab, closing a tab never changes its panes, and the selected pane marks no tab. Its "O" and every other way to open a session go through `openSession`.
10. **Keys.**
    - **Ctrl Shift ] / Ctrl Shift [**: next / previous tab, in strip order, wrapping, everywhere (a terminal included under `app_first`). Matched on the physical bracket keys (`code`), because Shift changes `key` to `}` and `{`.
    - **Ctrl Tab / Ctrl Shift Tab**: previous / next *recent* tab (most recently used first), **outside a terminal**. Inside a terminal they keep leaving it (S-GL-6; D1).
    - Three rows in Settings › Phím tắt ("Chuyển tab", "Về tab vừa dùng", and "Đóng tab", unbound by default), so they can be rebound and conflicts are flagged. Ctrl W is not taken. Alt 1–9 and Ctrl Shift ↑/↓ keep the sidebar order.
11. **Accessibility.** `role="tablist"` ("Phiên đang mở" / "Open sessions") with `role="tab"` children, `aria-selected`, one tab stop (the selected tab, or the first when none is selected). ← → Home End move the focus with **manual activation** (Enter or Space opens; activating on every arrow press would load every transcript it passes). Delete closes. The state is spoken through `aria-describedby`. × is not focusable.
12. **Cost (No-freeze).** The strip subscribes to the tabs store and to `view` and `currentSessionId`. Each tab selects only `{ title, agent, visual, unread }` of its session, with shallow equality, so a streaming session does not re-render the strip; a test pins it with a `Profiler`. Writing the tabs happens on a user action, never on an agent event; the writes are serialised and small. No effect or timer per tab.

**Rust (`ac-core`, through the Api)**
- Migration `0027_open_tabs.sql` (the next free number at merge time): `open_tabs(session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE, position INTEGER NOT NULL, focused INTEGER NOT NULL DEFAULT 0 CHECK (focused IN (0, 1)))` and a unique partial index so at most one row is focused.
- `model.rs` (ts-rs): `TabRef { session_id }` (a struct, so phase 3 adds `tab_id` and `kind` without breaking the Api) and `TabsState { tabs: Vec<TabRef>, focused: Option<String> }`.
- `Core::tabs_get() -> TabsState`: rows in `position` order joined to existing sessions. `Core::tabs_set(TabsState) -> TabsState`: one transaction that replaces the rows; it drops duplicates, unknown sessions and a focus that is not a tab, caps the list at 200 and returns what it stored.
- `src-tauri`: commands `tabs_get`, `tabs_set` (through `blocking`, like `session_focus`). `Api`: `tabsGet()`, `tabsSet(state)`; `TauriApi`; `FakeApi` (in memory, the same cleaning rules, `failNext` works); seed has no tabs.
- No event: there is one writer, the UI. `ON DELETE CASCADE` keeps the table right when the core deletes a session.

**Interfaces**
```ts
// ui/src/state/tabs.ts
useTabs: { tabs: string[]; recent: string[]; loaded: boolean; load(api): Promise<void>; open(id): void; close(id): string | null /* the id to select next */; remove(id): void }
// ui/src/state/ui.ts: openSession(id) calls useTabs.open(id); new closeTab(id) = the Sleep flow above, then useTabs.close
// ui/src/ui/hotkeys.ts: option `outsideTerminal?: boolean` (the chord does not fire while a terminal has focus); `code` matching for [ and ]
```

**Files**
- Rust: `crates/ac-core/src/db/migrations/0027_open_tabs.sql`, `db/mod.rs` (register), `crates/ac-core/src/tabs.rs` (new), `model.rs`, `lib.rs`, `src-tauri/src/commands/tabs.rs` (new) and `main.rs` (register), generated `ui/src/bindings/{TabRef,TabsState}.ts`, `docs/architecture/ARCHITECTURE.md` (a short section).
- New UI: `ui/src/state/tabs.ts`; `ui/src/features/tabs/{SessionTabs.tsx,SessionTab.tsx,tabs.css,tabKeys.ts}`; `ui/src/i18n/settings/look27.{vi,en}.ts`; tests beside them.
- Changed UI: `ui/src/app/TitleBar.tsx` and `titlebar.css` (grid to flex; `.brand` text, `.gsearch` and the title-bar `NeedsQueue` go); `ui/src/app/App.tsx` (restore, `<main id>` for `aria-controls`, the create helper Ctrl N and "+" share); `ui/src/state/ui.ts`; `ui/src/state/wire.ts`; `ui/src/ui/hotkeys.ts`; `ui/src/features/settings/shortcuts.ts` (three rows); `ui/src/ipc/{api,tauri,fake}.ts`; `ui/src/features/palette` (the "Đóng tab" action).
- Tests that move with the bar: `app/P3Shell.test.tsx` (the grid pin), `spec.test.tsx` (S-SH-1: `.gsearch kbd`), `features/palette/Palette.test.tsx`, `Palette.files.test.tsx` and `ime.test.tsx` (they find the pill by `titlebar.search`), `features/needs/NeedsQueue.test.tsx` (its title-bar cases render the pill through `<NeedsQueue />` or the status bar), `features/settings/W0.test.tsx`, `features/statusbar/StatusBar.counts.test.tsx`, and the Settings › Phím tắt tests (three more rows).
- Docs: SPEC (below), this plan, ROADMAP, TRACEABILITY.

**SPEC text (draft)**
- New **S-SH-4** Session tabs. The title bar (S-SH-1) shows the sessions you opened as tabs: state glyph, agent icon, title, and × on the selected or hovered tab. Opening a session by any route opens or selects its tab. Closing a tab (×, middle-click, Delete, or "Đóng tab") puts the session to sleep as Sleep does (S-CH-1, S-SE-10) and removes the tab; deleting a session removes it. The open tabs, their order and the focused tab are kept by the core and restored at launch. Ctrl Shift ] and [ switch tabs; Ctrl Tab and Ctrl Shift Tab go to the previous and next recent tab outside a terminal (S-GL-6 keeps them for leaving a terminal). Many tabs shrink, then scroll; the empty part of the bar drags the window.
- **S-SH-1** becomes: a 40 px title bar: the logo; the session tabs (S-SH-4); "+" (new session); the Command button (Ctrl K, opens the palette); on the right the window controls. The bar is a drag region.
- **S-TEAM-4**: the needs-you queue opens from the status bar. **S-GL-4** gains the tab keys. **S-GL-6** says that Ctrl Tab leaves a terminal only inside one.

**Strings** (`look27`): `tabs.label`, `tabs.close` ("Đóng tab {title}"), `tabs.new` ("Phiên mới"), `titlebar.command` ("Lệnh" / "Command"), and the three `settings.shortcut.*` rows. Wording follows GLOSSARY ("phiên", "Cần bạn"); GLOSSARY gets one row, "the palette button → Lệnh".

**Failing tests first** (`// S-SH-4`, `S-SH-1`, `S-GL-6`, `S-GL-4`, `S-SE-10`)
- Rust (`crates/ac-core`): `tabs_set_then_get_keeps_order_and_focus`; `tabs_set_drops_duplicates_unknown_sessions_and_a_stray_focus`; `tabs_set_caps_the_list`; `deleting_a_session_removes_its_tab`; `tabs_get_returns_only_existing_sessions`.
- FakeApi and Api: `fake_tabs_follow_the_core_rules`; `tabs_commands_run_through_blocking` (like `session_focus`).
- State: `tabs_open_at_the_end_and_never_twice`; `closing_picks_the_right_neighbour_then_the_left_then_none`; `recent_order_follows_use`; `load_restores_tabs_and_opens_the_focused_one`; `every_change_is_saved_in_order`; `a_failed_save_is_toasted_and_the_next_one_still_runs`.
- Strip: `every_open_path_opens_or_selects_its_tab`; `tab_shows_glyph_agent_title_unread_and_full_title_tooltip`; `deleting_a_session_removes_its_tab`; `no_tab_is_selected_outside_chat_and_a_click_returns`; `strip_is_a_tablist_with_one_tab_stop_and_manual_activation`; `many_tabs_shrink_then_scroll_and_keep_the_selected_one_in_view`; `a_transcript_update_does_not_rerender_the_strip`.
- Close: `close_x_middle_click_and_delete_sleep_a_running_session_after_asking`; `an_idle_agent_sleeps_without_asking`; `a_cancelled_or_failed_sleep_keeps_the_tab`; `a_session_with_nothing_to_end_just_loses_its_tab`; `closing_the_selected_tab_selects_a_neighbour_or_shows_home`; `a_lead_with_running_workers_asks_about_them`.
- Bar: `title_bar_order_logo_tabs_plus_command_window_controls`; `no_needs_pill_and_no_settings_button_in_the_bar`; `plus_opens_create_for_the_open_sessions_project`; `command_button_opens_the_palette`; `drag_region_is_deep_and_the_tabs_are_buttons`.
- Keys: `ctrl_shift_brackets_cycle_tabs_in_strip_order_and_wrap` (by `code`); `ctrl_tab_goes_to_the_previous_recent_tab_outside_a_terminal`; `ctrl_tab_still_leaves_a_terminal`; `alt_digits_and_ctrl_shift_arrows_keep_sidebar_order`; `settings_lists_the_tab_rows_and_a_rebinding_is_followed`; `ctrl_w_is_never_taken`.

**Verify**
- Rust is changed (`model.rs` is a shared path), so before READY: `cargo test --workspace --all-features --no-fail-fast`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check`, the typecheck, and the **full** vitest once in an exclusive slot. It is a full gate. Rust builds use `D:/ac-targets/w3` with the four flags.
- UI first: `npm --prefix ui test -- src/state src/features/tabs src/app src/features/needs src/features/palette src/features/settings src/features/grid src/features/terminal src/features/sidebar src/features/chat src/ui src/i18n src/a11y.test.tsx src/spec.test.tsx src/ime.test.tsx src/features/statusbar`.
- `node scripts/traceability.mjs`, then `--check`.
- **Shots** (headless, FakeApi, own port; tabs seeded through the FakeApi's `tabsSet`, which also exercises the restore): 1440×900, 1280×720 and 960×600, dark and light, vi and en, each with: no tab; 1 tab; 5 tabs; 20 tabs (the selected one scrolled into view); long titles; hover and keyboard focus on a tab; a needs-you tab beside a running one and an unread one; the Sleep confirmation opened from ×. One more shot of Settings › Phím tắt with the new rows.
- **Accepted gaps:** the native window drag and the double-click maximize belong to Tauri and cannot run in a browser (the user checks them at the first real-app run); FakeApi proves no IME or screen reader; no scrollback, split or process survives a quit before phases 4 to 6.

**Decisions (default in bold; the CEO or the user may change any)**
- **D1 Ctrl Tab.** The reference binds Ctrl Tab to the previous recent tab everywhere. S-GL-6 reserves it inside a terminal as the keyboard way out. **Tabs take it outside a terminal; inside one it keeps leaving it; Ctrl Shift ] / [ switch tabs everywhere.** Taking it everywhere would remove an accessibility rule, so not without the user.
- **D2 Close.** **× puts the session to sleep, as the reference ends the terminal; a transcript is never removed.** The reference also removes the terminal's saved history; the core saves none across a restart today (phase 5 adds it, and then close removes it). The existing switch "Cho ngủ agent đang chạy" (`general.confirm_close_running`) is the reference's "Don't ask again". Alternative: × only removes the tab and the session keeps running.
- **D3 Startup.** **Open the focused tab, as the reference does.** Opening it marks that session as read, as opening any session does. Nothing else is started: restart recovery works as today.
- **D4 Order.** **A new tab goes to the end; drag to reorder is phase 2.**
- **D5 Wording.** **"Lệnh" / "Command"** for the palette button.
- **D6 Bar.** **Needs queue (status bar) and Settings (sidebar footer) leave the bar, as the user asked.** The sidebar toggle, ··· menu and back / forward wait for phase 2.

**Benchmark:** the reference's own tab strip (one row, selected brighter with a colour bar, × on hover or selection, middle-click closes, overflow scrolls instead of wrapping), and browser and editor tab strips.

> NOTE (W3, 02/12/2026, facts the plan left open): (1) The close flow is one module, `features/tabs/closing.ts` (`requestCloseTab`, `sleepThenClose`, `stopLeadThenClose`); ×, middle-click, Delete, the palette's "Đóng tab" and the `close-tab` key all call `requestCloseTab`, and the strip renders its two dialogs. (2) "+" and Ctrl N share `app/newSession.ts` (`openCreateForOpenSession`), so `TitleBar` does not import `App`. (3) A tab carries `data-tab-session`, not `data-session-id`: `SessionMenu.tsx` finds its card as the first `[data-session-id]` in the document, and a tab in the bar would have been taken for it. (4) The selected tab's 2 px mark is drawn inside the tab (an inset shadow): a box in a scrolling strip cannot overlap the bar's bottom border. In Windows high contrast the global `[aria-selected="true"]` and `:focus-visible` rules of `styles/base.css` draw the selection and the ring. (5) `features/settings/panes/shortcuts/actions.ts` gains the search keywords of the three rows (a test asks for three per row), and `showSession` in `app/sessionKeys.ts` is exported for the tab keys. (6) The `tabs.close` string and `aria-controls` were not needed: × is pointer-only and `aria-hidden`, and there is no tab panel. `titlebar.search` is no longer used. (7) Old tests that moved with the bar: `P3Shell`, `Shell`, `spec`, `Palette`, `Palette.files`, `ime`, `NeedsQueue`, `StatusBar.counts` and `shortcuts` (the number of rows).

> VERIFIED NOTE (02/12/2026, CEO R1 APPROVED 01:23 at 08d2bb9d, review `work/reviews/m20-t27-review-r1.md`; the follow-up commits e816854d, 8f4259f6, f2dddb9a, 49d84a7a and 2f3326ae were read and approved): Rust: migration `0027_open_tabs`, `tabs.rs` (6 tests, RED seen first), `tabs_get` / `tabs_set` through `blocking` with their guard test. UI: strip, tab, one closing function, tab keys, the bar, the Command button, the palette action, three Settings rows. Evidence at 10bb503d (main 51bdcf0a merged): ac-core lib 1745 passed and 1 load flake (`team::tests::cancel_releases_everything_as_before`, "release retries did not finish", in a file this task does not touch; green alone 3 of 3), the DB integration files green (core_open pins schema version 25, sessions, db_m13 to m17, accounts_review, ops_backup_scope, ipc_heads, agent_controls, session_modes, session_peek, settings_ui_scale), `agent-console` 89 passed, clippy and fmt exit 0, typecheck exit 0, the whole vitest 334 files and 4005 tests, 120 pictures in `agent-console-files/screenshots/2026-12-02/m20-t27-w3/`. The cascade test was shown red twice: without ON DELETE CASCADE (the delete itself fails) and without any foreign key (only the new count of `open_tabs` rows fails). Accepted gaps: the native window drag, the double-click maximize and the real Ctrl Tab belong to the first real-app run; FakeApi proves no IME or screen reader; no scrollback, split or process survives a quit (phases 4 to 6). Notes for later: N4 (deleting the open session) is Behaviour 13 of T28; N5 (the selected tab at 960 px) is a NOTE under T20.

### Task M20-T28 (U+R): The bar and the tab details (phase 2 of the tab model)

> NOTE (CEO DECISION 02/12/2026 14:40): menu count corrected to SEVEN, exactly the actions and three separators in Behaviour 4. The 13:34 word "eight" was a miscount. Global mouse/key navigation lives in App.tsx because Settings unmounts TitleBar; Back closes Settings and Forward does nothing there (CEO 13:34).

> NOTE (CEO DECISION 02/12/2026 12:52): T28a trước bản 0.3.0 chỉ làm UI: Behaviour 1 (+ vẫn mở Phiên mới), 2, 3, 4, 10 (hai dòng điều hướng chưa gán phím), 11–13; D3, D4, D7, D9, D10. T28b chuyển sang M23-T03 sau bản 0.3.0: lõi Rust pinned, menu tab, ghim, kéo đổi thứ tự, đóng nhiều tab với bulk Sleep dùng chung, ô tìm + và bốn dòng phím còn lại. Chi tiết T28b giữ bên dưới; T28a dùng cổng UI nhanh.

- [x] **M20-T28a:** phần UI trong NOTE trên đã hoàn tất; CEO duyệt vòng 2 ngày 02/12/2026. Menu ···, ẩn/hiện thanh bên, lịch sử lùi/tiến, hai dòng phím chưa gán, D10 và nút Lệnh cố định đã có test; cổng UI xanh 341 tệp / 4041 test, 48 ảnh đã kiểm tra. Các ô T28b bên dưới vẫn thuộc M23-T03.
- [x] **M20-T28b (M23-T03):** ghim tab và lưu trạng thái ghim, menu tab, kéo đổi thứ tự, đóng nhiều tab với bulk Sleep dùng chung, ô tìm + và bốn dòng phím chưa gán.

> APPROVED by the CEO on 02/12/2026 as M20-T28, with D1-D9 accepted as written (review `work/reviews/r7-bar-plan-review.md`). It belongs to the new look
> because the user's own reference picture for T27 shows the ··· menu, the sidebar toggle and back / forward next to the tabs; the release waits for M20 by the user's word.
> If the user wants the release sooner, S3-S5 can move after it. The work starts after T27 is MERGED. Order for the owner: T27 READY and gate, this text's docs commit,
> S1-S2, T20 once T19 is MERGED, S3-S5, S6. The text is name-free: "the reference" is the desktop app the user pointed at.

**Goal.** The title bar gets the rest of the reference's bar on top of T27's strip: a menu button (···), a sidebar toggle, back / forward between visited sessions, a right-click menu on a tab,
pinned tabs, drag to reorder, bulk close, and a "+" that opens one search field over open tabs, sessions, files and new agents. No new dependency.
**Depends:** T27 MERGED (it owns `open_tabs`, `useTabs`, `closing.ts`, `SessionTab` and the bar's CSS). Independent of the later phases except for one thing: phase 3 (several tabs per session) turns `open_tabs`
into `(session_id, tab_id, kind)`, so this task adds its one column (`pinned`) to the table as T27 left it and keeps `TabRef` a struct.
**Size.** M (3-7 worker-days). The Rust part is small (one column, one rule), but `model.rs` and a migration are shared paths, so the FULL gate applies.

#### The reference, mapped onto ours

| Reference | After T27 | In this task |
|---|---|---|
| The bar: logo, **···** (the application menu), **sidebar toggle**, **back / forward**, tabs, **+**, Command, a panel toggle, window controls | Logo, tabs, "+" (Create), Command, window controls | Add the three buttons on the left of the strip |
| **Back / forward** between visited tabs | `useTabs.recent` (for Ctrl Tab) only | A navigation history of sessions, separate from the recent list |
| The ··· menu holds the application's own commands (new, settings, quit...) | These commands are scattered: the palette, the sidebar footer, the window's close button | One menu, built from the same actions as the palette |
| A tab's right-click menu; **pin**; **drag a tab to reorder**; close others | × / middle-click / Delete only | Context menu, pin, drag, bulk close |
| The tab strip's **+** is an **omnibox**: one field over open tabs, files, URLs and agents; it prefers an open tab over a duplicate | "+" opens the Create dialog (what Ctrl N does) | "+" opens the omnibox; Create stays on Ctrl N and as the omnibox's last row. No URLs: there is no browser tab |
| A **panel toggle** on the right of the bar | Not built: the user asked for the window controls alone on the right (T27 D6) | **Not built** (D7) |

#### What is there today (read in code, T27's branch)
- `app/TitleBar.tsx` and `titlebar.css`: a flex row, 40 px, `data-tauri-drag-region="deep"`; buttons and tabs are `<button>`s, which Tauri's drag script skips.
- `state/tabs.ts` (`tabs`, `recent`, `load`, `open`, `close`, `remove`, `save`), `features/tabs/{SessionTabs,SessionTab,closing,tabKeys}`; the table `open_tabs(session_id PK, position, focused)` and `TabRef { session_id }`.
- The sidebar's own bulk Sleep (`Sidebar.tsx`: `runBulk`, `sleepAskingLeads`, `executeBulk`, `SleepConfirm runningCount`, the lead-with-workers question) is inline in the component.
- `ui/Menu.tsx` (anchored under a button or at a point; items, separators, heads; an overlay: shortcuts stay silent while it is open). `Icon` has `dots`, `pin`, `chevl` and `chevr`, and no sidebar glyph.
- The palette has the modes `all | files | contents` (`state/ui.ts` `PaletteMode`), `buildResults`, `useFileSearch` (`filesFind`, 100 ms debounce) and a session source; its actions list is inline in `Palette.tsx`.
- `useUi.setSidebarCollapsed` and `sidebarIsCollapsed` (with the narrow-window overlay rule), the window calls `windowClose` and `appQuit`, and `reloadWindow`.
- Tauri on Windows takes the webview's HTML5 drag and drop for file drops, so a tab drag uses pointer events.

#### Behaviour
1. **The bar**, left to right: logo | ··· | sidebar toggle | back | forward | strip | "+" | Command | empty space (drags) | window controls. At 960 px the strip still has about 500 px (four tabs at 120 px); nothing else moves.
   > NOTE (user 02/12/2026): Lệnh is fixed at the right end, before the window controls.
2. **Sidebar toggle.** An icon button (a new `sidebar` glyph in `Icon.tsx`) that does what Ctrl B does (`setSidebarCollapsed(!sidebarIsCollapsed)`, the narrow-window overlay rule included). `aria-pressed` = the sidebar is shown;
   the name is the existing `sidebar.collapse` / `sidebar.expand` text; its tooltip names the live Ctrl B binding (S-UX-8). The sidebar footer's own button stays.
   > NOTE (CEO review T28a r1, 02/12/2026): the toggle's name is fixed, `palette.toggleSidebar`; `aria-pressed` carries the state (APG toggle button).
3. **Back / forward.** `state/nav.ts`: `history` (session ids, no two equal neighbours, at most 50) and a cursor. Every `openSession` that is not itself a back / forward step pushes its session and drops the forward entries.
   Back and forward show the previous / next entry whose **tab is still open and whose session still exists**; the others are skipped and dropped. The buttons are disabled at the ends and their tooltips name the target ("Quay lại: <title>").
   The history is **not** saved across a launch. The mouse's back and forward buttons do the same anywhere in the window except over a terminal. No default keys (Alt+Arrows belong to the shell and the composer); two unbound rows in Settings › Phím tắt.
4. **··· menu.** `ui/Menu` anchored under the button. Items, each an existing action with its **live** key hint: Phiên mới... (Ctrl N), Thêm dự án..., separator, Xem song song, Cơ sở dữ liệu (Ctrl Shift D), separator, Cài đặt,
   Tải lại cửa sổ, separator, Thoát (the same flow as the window's close button, with its running-work question). The palette and the menu read **one** list (`appActions(t)`, extracted from `Palette.tsx`), so a new action cannot be in one and not the other (D4).
5. **Tab context menu** (right click, or the Menu key / Shift F10 on a focused tab): Đóng tab; Đóng các tab khác; Đóng các tab bên phải; Đóng tất cả; separator; Ghim tab / Bỏ ghim tab; Chuyển sang trái; Chuyển sang phải (so a reorder needs no pointer);
   separator; Hiện trong thanh bên (select and scroll to the card, expanding its project); Sao chép đường dẫn. Sleep, Wake, Edit and Delete stay in the sidebar's menu: a tab menu is about tabs.
6. **Bulk close** (the three "Đóng ..." items) takes the unpinned target tabs and runs the sidebar's bulk Sleep over them (the code is **extracted** from `Sidebar.tsx` into one module both call): ONE `SleepConfirm` with `runningCount`
   when a turn is in flight (unless Settings › Chung says not to), ONE question for the leads with running workers, then the sleeps, then the tabs go. A failed sleep keeps its tab and is toasted with the count, as the sidebar does.
   A selected tab that is closed passes the selection to the nearest kept tab (T27's rule).
7. **Pin.** A pinned tab sits at the start of the strip, in its own order, compact (state glyph and agent icon, 40 px; the title is the tooltip), with no ×; middle-click and Delete do nothing ("Bỏ ghim tab" first). Bulk closes skip pinned tabs.
   Pinning moves a tab to the end of the pinned group, unpinning moves it to the start of the others. The pinned state is saved in the core.
8. **Drag to reorder.** Pointer events with a 4 px threshold and pointer capture; the dragged tab follows the pointer on the X axis and the others slide (CSS transforms set on the elements, **no React state per pointer move**); the drop saves the order once.
   A tab moves only inside its own group (pinned or not), the strip scrolls at its edges, Esc cancels, and a click that did not cross the threshold is a click. The pure function `reorderIndex(rects, pointerX, from, group)` decides the target and is unit-tested without a DOM.
9. **"+" omnibox.** "+" and a palette action "Tab mới" open the palette in a new mode `tab` (same component, same search, centred like the palette; D2). Placeholder: "Tìm tab, phiên, tệp, agent..." / "Search tabs, sessions, files, agents...".
   Rows, in order: **open tabs** (a session that has a tab is that tab: Enter selects it and no duplicate row exists); **sessions** without a tab (title, branch; Enter opens it, which makes its tab); **files** of the open session's worktree
   (`filesFind`, opens the viewer as the palette does); **new agent** rows: "Phiên Claude mới", "Phiên Codex mới", "Terminal mới" (the Create dialog with the agent and the open session's project preselected); last row "Phiên mới..." (the Create dialog as Ctrl N opens it).
   With an empty query: the three most recent sessions that have no tab, then the agent rows. No URL rows. Titles only (no content search): the omnibox is for jumping, the palette remains the search.
10. **Keys.** All new rows are in Settings › Phím tắt (so S-UX-8 and the conflict flags apply) and **unbound by default**: Quay lại tab, Tiến tới tab, Ghim tab, Dời tab sang trái, Dời tab sang phải, Tab mới. Reason: every obvious default
    (Alt+Arrows, Ctrl+T, Ctrl+Shift+PageUp) collides with the shell, readline or the terminal's scrollback; the buttons, the menu and the palette reach every action.
11. **Accessibility.** The new buttons have names and tooltips; the ··· menu and the tab menu are the shared `Menu` (arrow keys, Esc returns the focus to the button or the tab). Reorder has a keyboard path (the menu items).
    A pinned tab keeps `role=tab` with its title in the accessible name although it shows only icons. Drag is an extra, never the only way.
12. **Cost (No-freeze).** The strip must still not draw on agent events (T27's Profiler test stays). A drag renders no `SessionTab` per pointer move (a Profiler test). The omnibox's first paint is under 50 ms and a keystroke under 16 ms over 5 000 sessions
    (a local title filter; files are debounced 100 ms as in the palette). `tabs_set` stays fire-and-forget and serialised; a drop is one write.
13. **Deleting the open session** (CEO review of T27, N4). Today it shows the home screen while closing its tab selects the neighbour. Default (D10): deleting the open session selects its neighbour tab as closing does, and the home screen only when no tab is left
    (`wire.ts`, `session-removed`; a project removed with several open sessions removes them all first and then selects one).

#### Rust (`ac-core`, through the Api)
- Migration `0028_open_tabs_pinned.sql` (the next free number at merge time): `ALTER TABLE open_tabs ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1));` Existing rows become unpinned.
- `model.rs`: `TabRef { session_id, pinned: bool }` with `#[serde(default)]`. `TabsState` is unchanged.
- `tabs::get` returns `pinned`; `tabs::set` also **stable-partitions the pinned tabs first** after T27's cleaning (so no client can store an unpinned tab before a pinned one) and returns what it stored.
- `Api`, `TauriApi` and `FakeApi`: the same calls (`tabsGet`, `tabsSet`); the FakeApi applies the same rule. No new command, no event.

#### Interfaces
```ts
// ui/src/state/tabs.ts (T27) gains: pinned: Set<string> (a view of the saved flag), pin(id, on), move(id, to), closeMany(ids): string | null /* the id to select next */
// ui/src/state/nav.ts (new): useNav: { history: string[]; cursor: number; push(id); back(): string | null; forward(): string | null; canBack: boolean; canForward: boolean }
// ui/src/features/tabs/reorder.ts (new): reorderIndex(rects: {left: number; width: number}[], pointerX: number, from: number, group: {start: number; end: number}): number
// ui/src/features/tabs/closing.ts (T27) gains: requestCloseTabs(ids: string[]) (the bulk flow); the sidebar's runBulk / sleepAskingLeads / executeBulk move to features/sidebar/bulkSleep.tsx
// ui/src/state/ui.ts: PaletteMode gains "tab"
```

#### Files
- Rust: `crates/ac-core/src/db/migrations/0028_open_tabs_pinned.sql`, `db/mod.rs`, `tabs.rs`, `model.rs`; the generated `ui/src/bindings/TabRef.ts`; `docs/architecture/ARCHITECTURE.md` (section 23 gains `pinned`).
- New UI: `state/nav.ts`; `features/tabs/{reorder.ts,TabMenu.tsx}`; `features/bar/{AppMenu.tsx,NavButtons.tsx,SidebarToggle.tsx}`; `features/palette/appActions.ts` (extracted); `features/sidebar/bulkSleep.tsx` (extracted); `i18n/settings/look28.{vi,en}.ts`; tests beside them.
- Changed UI: `app/TitleBar.tsx` and `titlebar.css`; `features/tabs/{SessionTab.tsx,SessionTabs.tsx,tabs.css,closing.ts,tabKeys.ts}`; `state/{tabs.ts,ui.ts,wire.ts}`; `features/palette/{Palette.tsx,search.ts}`; `features/sidebar/Sidebar.tsx` (uses the extracted bulk Sleep);
  `features/settings/shortcuts.ts` (six rows) and `panes/shortcuts/actions.ts` (keywords); `ui/Icon.tsx` (a `sidebar` glyph); `ipc/fake.ts`.
- Tests that move: `Sidebar.select.test.tsx` and `Sidebar.sessions.test.tsx` only if the extraction changes a call (it should not); the shortcut tests (rows 22 to 28); the `Palette` tests (a new mode); the title-bar tests of T27 (the bar gains three buttons).
- Docs: SPEC (below), this plan, ROADMAP, TRACEABILITY.

**SPEC text (the ids are added by this task's docs commit)**
- **S-SH-5** Navigation history. Back and forward move between the sessions you visited whose tabs are open; the history is not kept across launches.
- **S-SH-6** Tab omnibox. "+" opens one field over open tabs, sessions, files and new agents; an open tab is preferred over a duplicate row.
- **S-SH-7** Tab details. Tabs can be pinned (compact, first, no ×, kept by bulk closes), reordered by drag or from the tab's menu, and closed in bulk (one question for the running turns); the tab's right-click menu lists them.
- **S-SH-8** Bar menu and sidebar toggle. The ··· menu lists the application's actions with their live keys; the toggle shows and hides the sidebar as Ctrl B does.
- **S-SH-1** becomes: the bar is the logo; the ··· menu; the sidebar toggle; back and forward; the session tabs; "+" (the tab omnibox); the Command button; the window controls.
- **S-GL-4** gains the six unbound rows.

**Strings** (`look28`): `tabs.pin`, `tabs.unpin`, `tabs.closeOthers`, `tabs.closeRight`, `tabs.closeAll`, `tabs.moveLeft`, `tabs.moveRight`, `tabs.revealInSidebar` (the menu reuses `palette.closeTab` and `session.copyPath`; sentence case), `nav.back` ("Quay lại: {title}"), `nav.forward`, `bar.menu` ("Menu"),
`bar.menu.quit`, `omnibox.placeholder`, `omnibox.newClaude`, `omnibox.newCodex`, `omnibox.newTerminal`, `omnibox.recent`, and six `settings.shortcut.*` rows. Words follow GLOSSARY (`tab`, `phiên`); GLOSSARY gains "ghim" for pin.

**Failing tests first** (`// S-SH-1`, `S-SH-4`, `S-SH-5` to `S-SH-8`, `S-GL-4`, `S-SE-10`)
- Rust: `tabs_set_keeps_pinned_tabs_first_in_their_order`; `pinned_round_trips_through_get`; `migration_adds_pinned_defaulting_to_unpinned`.
- FakeApi: `fake_tabs_keep_pinned_first`.
- State: `pin_moves_the_tab_to_the_end_of_the_pinned_group_and_unpin_to_the_start_of_the_rest`; `move_stays_inside_its_group`; `close_many_returns_the_next_tab_to_select`; `history_back_and_forward_follow_visits`; `a_new_visit_drops_the_forward_entries`;
  `history_skips_closed_tabs_and_deleted_sessions`; `history_is_capped_at_50`; `deleting_the_open_session_selects_its_neighbour_tab`.
- Reorder: `reorder_index_uses_the_midpoints`; `reorder_index_stays_inside_the_group`.
- Bar: `bar_order_logo_menu_sidebar_toggle_back_forward_strip_plus_command_controls`; `sidebar_toggle_does_what_ctrl_b_does`; `back_and_forward_buttons_disable_at_the_ends_and_name_the_target`;
  `mouse_back_and_forward_navigate_except_over_a_terminal`; `menu_lists_the_actions_with_live_key_hints`; `menu_quit_runs_the_window_close_flow`; `palette_and_menu_read_one_action_list`.
- Tab menu: `context_menu_items_and_what_they_do`; `close_others_asks_once_with_the_running_count`; `a_lead_with_workers_asks_one_question_in_a_bulk_close`; `pinned_tabs_have_no_x_ignore_middle_click_and_survive_bulk_closes`;
  `show_in_sidebar_selects_and_reveals_the_card`; `the_menu_key_opens_the_tab_menu`.
- Drag: `dragging_a_tab_moves_it_and_saves_once`; `a_drag_stays_inside_its_group`; `esc_cancels_a_drag`; `a_click_below_the_threshold_is_a_click`; `a_drag_renders_no_tab_per_pointer_move` (Profiler).
- Omnibox: `plus_opens_the_omnibox_with_its_placeholder`; `an_open_tab_is_preferred_to_a_duplicate_row`; `enter_on_a_session_without_a_tab_opens_it_and_its_tab`; `agent_rows_open_create_with_the_agent_and_the_project`;
  `files_of_the_open_session_open_the_viewer`; `empty_query_shows_recent_sessions_without_a_tab_then_the_agents`; `omnibox_filters_five_thousand_sessions_in_a_frame`.
- Keys: `settings_lists_the_six_new_rows_unbound`.

**Slices** (each ends green; one short Rust window)
S1 Rust, FakeApi, `state/tabs` (pin, move, closeMany) and `state/nav`. S2 the bar: sidebar toggle, back / forward, the ··· menu and the extracted `appActions`. S3 the tab menu, the pinned look, the extracted bulk Sleep and bulk close.
S4 drag to reorder. S5 the omnibox. S6 SPEC, TRACEABILITY, shots, closure. Slots: one cold Rust build (about 15 min), UI runs of one folder each, one shots run, one final check (FULL gate: shared paths).

**Verify**
- Rust is changed, so the gate is FULL: `cargo test --workspace --all-features --no-fail-fast`, clippy `-D warnings`, fmt, the typecheck and the full vitest once (the CEO's gate covers what a worker does not run).
- UI first: `npm --prefix ui test -- src/state src/features/tabs src/features/bar src/app src/features/palette src/features/sidebar src/features/settings src/ui src/i18n src/a11y.test.tsx src/spec.test.tsx src/ime.test.tsx`.
- `node scripts/traceability.mjs`, then `--check`.
- **Shots** (headless, own port, FakeApi): the bar at 1440, 1280 and 960 in dark and light, vi and en: all six new controls; a pinned group beside normal tabs; the tab menu open; a drag **in progress** (Playwright pointer events, a shot mid-drag);
  the omnibox with a query and with none; the ··· menu open; back disabled at the start.
- **Accepted gaps:** the mouse's back / forward buttons and the native drag belong to the real window (first real-app run); FakeApi proves no IME or screen reader.

**Decisions (accepted by the CEO on 02/12/2026; the user may change any)**
- **D1 "+".** **The omnibox, as the reference does; Create stays on Ctrl N and as its last row.**
- **D2 Omnibox surface.** **The palette component in a new mode (a centred modal), not an anchored dropdown:** the search, the file source and the keyboard model are already tested. An anchored popover is a later polish.
- **D3 History.** **Tabs only, not saved, 50 entries, mouse buttons on, keys unbound.**
- **D4 ··· menu.** **Existing actions only, from the one list the palette reads** (a small extraction from `Palette.tsx`).
- **D5 Pinned.** **No ×, middle-click and Delete ignored, skipped by bulk closes.**
- **D6 Bulk close.** **Sleep, with one question and a count (the sidebar's bulk Sleep, extracted).**
- **D7 Panel toggle on the right.** **Not built** (the user's T27 correction: the window controls alone on the right). The Details pane keeps Ctrl Shift G and its own button.
- **D8 Drag.** **Pointer events, not HTML5 drag and drop** (Tauri on Windows takes webview drops for files).
- **D9 Default keys.** **All six unbound** (Behaviour 10).
- **D10 Deleting the open session.** **Select the neighbour tab, as closing does** (Behaviour 13, from the CEO's note N4 on T27); the alternative is today's home screen.

**Benchmark:** the reference's own bar and tab strip (one row, a ··· menu, a sidebar toggle, back / forward, a "+" omnibox, pinned and draggable tabs), and browser tab strips (Chrome's pinned tabs and tab menu; Firefox's tab drag).

## The Mac look (approved for now by the user on 02/12/2026)

On 02/12/2026 at 13:31 the user approved demo 3 ("tạm thời chấp nhận vậy đi"). It replaces identity B "Terminal" on
every screen with a solid Mac-style look: no glass, no transparency, Inter type.

- T29–T32 apply it.
- T20 (rewritten here) finishes the light theme, the background image and small windows.
- T21 closes the milestone against demo 3 instead of B3/B4.

**Reference:**
- The demo is `Desktop/agent-console-files/giao-dien-toi/termplex-mac-demo-3-inter.html`, outside the repo: skin "Kiểu
  Mac", type "Mảnh (bản 3)".
- T29 copies it to `docs/design/identity/mac/demo-3.html` and adds four PNGs made with headless Edge: Chat and
  Terminal, dark and light, 1400×960 at 125 %. These are the mocks from now on.
- For a value this plan does not list, read the demo's `.mac` and `.mac.t3` rules.
- Where the demo and this plan differ, the plan wins. Values are snapped to `scale.test.ts`.

**Goal:** S-VI-19 (new) and the amended S-VI-1, -3, -4, -5, -6, -7, -10, -11, -17, S-CH-2 and S-SH-1 (Appendix F).

**Global constraints:**
- **One look.** There is no skin switch, no `.mac` class and no setting. Tokens and CSS change in place.
- **No new dependency.** The only new files are the Inter woff2 subsets and their licence, bundled like JetBrains Mono
  (ARCHITECTURE §22). Geist and its licence are removed.
- **The scale stays.** The demo's off-scale values snap to `scale.test.ts`:
  - radius: 7 → 8, 5 → 4, 16 → `--radius-xl` (14);
  - font size: 11.5 → 12 (11 in the status bar), 9.5 → 10, 13.5 → 14, 14.5 and 15 → 14 (titles);
  - line-height: 1.55 → 22px at 14px;
  - odd spacing → the even value next to it.
  - The one new radius is `--radius-bubble` (Appendix G), used through `var()`.
- **No raw colour** outside `tokens.css`, `features/terminal/theme.ts`, `features/sidebar/colors.ts` and the fakes, as
  before.
- **The window frame does not change.** `decorations: false` stays. The demo's outer 12px corners and its drop shadow
  are not drawn: Windows draws the window.
- **Type:**
  - Inter 400 by default.
  - 500 only for the primary button and the selected segment.
  - 600 only for titles, section labels, counts, badges and the needs-you block.
  - Mono (JetBrains Mono 400) only for code, commands, the terminal and fields where a path or command is typed
    (`.input-mono`).
  - Data (paths, branches, hosts, times, counts, sizes, tokens, money) uses `var(--font-data)` with
    `font-variant-numeric: tabular-nums`. Each area task switches its own selectors (the CEO's inventory lists them by
    area), and no task switches another area's.
- **"›"** is the logo's glyph only (S-VI-4 amended). Every other mark is removed by the task that owns its file.
- **Old pins.** A test that pins the old look is rewritten to the new rule, first, by the task that owns its file, and
  seen to fail for the right reason. A test is never deleted to make room. It names the S-VI id it now proves.
- **Strings.** A new or changed string goes through `t()` with vi and en, in a `look<nn>` fragment (COMMON rule).
  T32's change to `look12.reply` edits that fragment in place.

**Order and owners.** At any time each file has one owner.
1. **T29 (foundation) first.** It may start before M20-T28a merges: no file overlaps.
2. **Then, in parallel** (their file lists do not overlap):
   - T30 (chrome), after T29 and T28a are MERGED;
   - T31 (chat) and T32 (terminal, Details, split view, data panes), after T29 is MERGED.
3. **After T29 merges:**
   - `tokens.css` belongs to T32, for the `--terminal-*` lines only;
   - `primitives.css`, `base.css` and `fonts.css` are frozen until T20;
   - `surfaces.ts` and `background.css` belong to T30.
   - A task that needs a new token or primitive asks the CEO on BOARD.
4. **T20 after T29–T32, then T21.**

**Review focus:** side by side with demo 3 at 1440×900 and 960×600, dark and light, vi and en. The CEO checks:
- the a11y PAIRS;
- "›" only in the logo;
- mono only for code, commands, the terminal and typed paths;
- no task restyling another task's file.

---

### Task M20-T29 (U): Mac look, foundation (tokens, Inter, controls, rules)

> NOTE (CEO review T29 r1): `.btn-default` is this codebase's primary variant and keeps `--primary`; the `--fill` rule covers secondary and text ghost buttons. The shared segmented selected tile also covers `aria-checked="true"` radios (CEO 02/12/2026 16:09).

**Files:**
- Tokens: `ui/src/styles/tokens.css`, `ui/src/styles/tokens.test.ts`.
- Fonts:
  - `ui/src/styles/fonts.css`;
  - `ui/src/assets/fonts/`: add `Inter-latin.woff2`, `Inter-latin-ext.woff2`, `Inter-vietnamese.woff2` and
    `OFL-Inter.txt`; delete `Geist-Variable.woff2` and `OFL.txt`;
  - `ui/src/features/fonts/fontStack.ts`, `fontStack.test.ts`, `FontPicker.test.tsx`;
  - `ui/src/features/settings/panes/appearance/Appearance.test.tsx`, its "Geist" pins only.
- Controls:
  - `ui/src/styles/base.css`, `ui/src/ui/primitives.css`, `ui/src/ui/primitives.test.tsx`, `ui/src/styles/fields.test.ts`;
  - `ui/src/a11y.test.tsx`, PAIRS values only.
- Docs:
  - `docs/product/SPEC.md` §26: Appendix F, word for word;
  - `docs/design/DESIGN.md`: type, marks, the Mac look;
  - `docs/design/DESIGN_SYSTEM.md`: Appendix G's table;
  - `docs/architecture/ARCHITECTURE.md` §22: Inter replaces Geist, still no new dependency;
  - `docs/design/identity/mac/`: demo 3 and the four PNGs;
  - `docs/product/TRACEABILITY.md`: regenerated.

> **NOTE (CEO 02/12/2026 15:51–15:52):** T29 adds six theme-specific project ink tokens and `projectInk` at all four drawing points; stored swatches and the 60% monogram mix stay unchanged. Contrast/hue/separation floors remain in force. Caller test pins and the existing Geist help/search text are updated with CEO authority.

**Depends:** nothing open. It runs beside M20-T28a.

**Interfaces:**
- **Tokens:** Appendix G, both themes.
  - Existing names get new values. `--chat-user-bg` gets real values (it has no use today).
  - New names: `--selection-fill`, `--fill`, `--field`, `--field-raised`, `--tab-on`, `--tab-shadow`, `--segment-on`,
    `--panel-line`, `--composer-bg`, `--composer-shadow`, `--radius-bubble`, `--font-data`.
  - `--terminal-*` is not touched here. T32 changes it.
- **Fonts:**
  - `--font-sans: "Inter", "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif`
  - `--font-data: var(--font-sans)`
  - `html { font-optical-sizing: auto }`
  - Inter variable (wght 100–900, opsz 14–32) in latin, latin-ext and vietnamese faces, with the unicode ranges of the
    JetBrains Mono faces.
  - `BUNDLED.ui = "Inter"`, and `preloadBundledFonts()` preloads Inter. The picker's "Đi kèm app" row reads Inter.
  - A stored app font "Geist" is not migrated: S-VI-17's one-line fallback note already covers it.
  - **Files from:**
    - the Google Fonts CSS API (`https://fonts.googleapis.com/css2?family=Inter:opsz,wght@14..32,100..900&display=swap`,
      fetched with a Chromium user agent): its latin, latin-ext and vietnamese `src` URLs;
    - the licence from `https://github.com/rsms/inter` (OFL-1.1).
    - The commit message gives each URL and its SHA-256.
- **Controls** (`primitives.css`; values from Appendix G):
  - **`.btn`:**
    - primary: 500, no shadow;
    - default, secondary and ghost: 400, filled `--fill`, no border;
    - icon-only ghost buttons: borderless and unfilled, as before;
    - radius 8.
  - **Fields:**
    - `.input`, `.select`, `.textarea`: `--field-raised` with a 1px `--border`, radius 8 (the textarea 10). The focus halo
      is unchanged.
    - `.input-compact` and `[type=search]`: filled `--field`, no border, 28px.
  - **Small pieces:**
    - `.badge`: `600 10px/14px var(--font-sans)`, radius 4, padding 2px 4px, on `--fill`, in `--muted-foreground`.
    - `.chip-count`: `600 11px/18px var(--font-data)`, tabular, 18px tall, radius 999px.
    - `.kbd`: `400 11px/16px var(--font-sans)` on `--kbd-bg`, 1px `--kbd-border`, radius 4.
    - `.section-label`: `600 11px/16px var(--font-sans)`, sentence case (no uppercase), `letter-spacing: .005em`, in
      `--meta-foreground`, padding-top 2px (S-GL-11).
  - **New `.segmented`:**
    - track: `--fill`, padding 2px, radius 8, gap 2px;
    - item: 12px, padding 4px 12px, radius 6, in `--muted-foreground`;
    - selected (`[aria-selected=true]`, `[aria-pressed=true]`): `--segment-on` with `--tab-shadow`, in `--foreground`,
      500.
  - **Unchanged here:**
    - `.tab-line`: T32 styles the Details tabs locally;
    - `.settings-segmented`: T30 moves it to `.segmented`.
- **Base:** body `400 14px/20px var(--font-sans)`. `.num` keeps tabular figures, and ligatures stay off.

- [x] **Failing tests:**
  - `tokens.test.ts`: `mac_tokens_match_appendix_g` (both themes, exact values), `font_sans_is_bundled_inter`,
    `inter_subsets_and_licence_are_bundled`, `geist_is_gone`;
  - `primitives.test.tsx`: `section_label_is_sentence_case_semibold_sans`, `kbd_and_badge_use_the_interface_font`,
    `ghost_and_default_buttons_are_filled`, `segmented_selected_item_is_raised`;
  - `fields.test.ts`: `search_field_is_filled_without_border`;
  - `fontStack.test.ts`: `bundled_ui_font_is_inter`.
  - Then rewrite the old pins, each naming S-VI-3 or S-VI-17:
    - `tokens.test.ts:23-58,107-130`;
    - `primitives.test.tsx:27-102,174-195,240-244`;
    - `fields.test.ts:13-29`;
    - `Appearance.test.tsx:17-29,274-287`;
    - `FontPicker.test.tsx:81-86,123`.
- [x] **PAIRS.** `a11y.test.tsx` passes on all 12 surfaces with the new values. A failing pair moves its foreground by
  the smallest step that passes, and the NOTE lists it.
- [x] **Docs** as listed under Files.
- [x] **Verify:**
  - `npm --prefix ui test -- src/styles src/ui src/features/fonts src/features/settings/panes/appearance src/a11y.test.tsx`
  - the full UI gate and `node scripts/traceability.mjs --check`
  - Shots of Chat, Terminal, Settings › Giao diện and the palette, dark and light, at 1440×900, next to the demo. Only
    colour, type and controls change; the layout waits for T30.

**Benchmark:**
- macOS Sonoma System Settings and Xcode 16: section labels 11px semibold in sentence case; filled controls.
- Linear: one interface font, with tabular figures for data.

---

### Task M20-T30 (U): Mac look, chrome (window grid, sidebar top, tabs, status bar, palette, settings nav)

**Files:**
- App shell: `ui/src/app/layout.css`, `ui/src/app/App.tsx` (the grid only), `ui/src/app/titlebar.css`,
  `ui/src/app/TitleBar.tsx`.
- Tabs: `ui/src/features/tabs/tabs.css`.
- Sidebar:
  - `ui/src/features/sidebar/sidebar.css`, `cards.css`, `Sidebar.tsx`, `SessionCard.tsx`;
  - new `ui/src/features/sidebar/SidebarTop.tsx`.
- Status bar: `ui/src/features/statusbar/statusbar.css`, `ui/src/features/needs/needs.css`.
- Palette: `ui/src/features/palette/palette.css`, and `Palette.tsx` for the mark only (`:227` is qa-batch-1's).
- Settings: `ui/src/features/settings/settings.css`, and `SettingsPage.tsx` for the header drag region only.
- Background: `ui/src/features/background/background.css`, `surfaces.ts`.
- Their tests:
  - `src/spec.test.tsx`, `src/app/P3Shell.test.tsx`, `TitleBar.test.tsx`;
  - `SessionTabs.test.tsx`, `Sidebar.look06.test.tsx`;
  - `StatusBar*.test.tsx`, `NeedsQueue.test.tsx`;
  - `Palette.look13.test.tsx`;
  - `W0.test.tsx` (the hover pin) and the background tests.

**Depends:** T29 and M20-T28a (the bar controls), both MERGED.

**Interfaces:**
- **Grid (S-VI-19):**
  - `.app` keeps its columns, `var(--railw) minmax(0,1fr)` plus the 340px Details column, and its rows,
    `40px minmax(0,1fr) 24px`.
  - `.sidebar` spans `grid-row: 1 / -1`. The title bar, main, Details and status bar start at column 2.
  - The sidebar, title bar and status bar sit on `--chrome` (`--sidebar` has the same value). The sidebar loses its
    right border.
  - `.main` is the sheet: `--background`, `border-top-left-radius: var(--radius-menu)` (12px), and a 1px `--panel-line`
    on its top and left. With Details open, the top line runs on over it.
  - The Details overlay keeps `top: 88px`.
- **Sidebar top:** `SidebarTop.tsx`, 40px, with `data-tauri-drag-region`.
  - The logo: 22×22, radius 6, `--primary` with "›" in `--primary-foreground`, `600 15px/1 var(--font-mono)`.
  - Then "Termplex" (`APP_NAME`), 600 13px.
  - The rail shows the logo only.
  - `TitleBar.tsx` loses `.brand`, since the logo moved.
- **Title bar:**
  - padding-left 8px;
  - from left to right: T28a's controls, the tabs, "+" and Command, then the window controls, as T28a left them.
- **Tabs (the look of S-SH-4):**
  - 28px, centred, radius 8, padding 0 10px, `flex: 0 1 186px`, min 120px, gap 2px;
  - no right border, no underline;
  - inactive: transparent, `--muted-foreground`, 400;
  - selected: `--tab-on` with `--tab-shadow`, `--foreground`, 400;
  - unread titles stay 600.
- **Sidebar:**
  - Section labels: T29's `.section-label`, with 16px above and 18px side padding.
  - The filter: T29's filled search field, 28px, margin 4px 10px 6px.
  - Rows `.nv` and `.ns`: still 28 / 44px, radius 8.
  - The selected row: `--selection-fill` at 400. The inset bar, the 600 weight and `.session-selection-mark` are
    removed.
  - `.session-time` and `.wbr` use `var(--font-data)`, tabular.
  - Counts: the needs count `.ncount` is a solid `--need-fill` pill, 18px. The other counts use `--fill`.
- **Status bar:**
  - `font: 400 11px/16px var(--font-data)`, tabular, padding-left 16px.
  - The needs-you block is a pill: 20px tall, radius 10, padding 0 10px, `margin-right: 8px`, centred, 600, in
    `--need-fill` / `--need-ink`.
- **Palette:**
  - `.palette-mark` is removed.
  - The selected row is `--selection-fill`, radius 8.
  - `.palette-heading` uses `.section-label`.
- **Settings:**
  - The nav "›" (`settings.css:26`) is removed; the selected nav item is `--selection-fill`, radius 8.
  - `.settings-segmented` moves to T29's `.segmented`.
  - The Settings window keeps its own header.
- **Background image:**
  - `surfaces.ts` and `background.css` follow the new grid, with the same contrast proof.
  - With an image, the sheet keeps its radius.

- [x] **Failing tests:**
  - `sidebar_spans_the_window_height_and_shows_the_logo` (S-VI-19)
  - `title_bar_has_no_brand_and_starts_after_the_sidebar` (S-SH-1)
  - `tabs_are_28px_pills_selected_is_raised` (S-VI-19)
  - `selected_row_is_a_fill_without_a_mark` (S-VI-4: sidebar, palette, settings nav)
  - `status_bar_uses_the_data_font_and_a_needs_pill` (S-VI-6)
  - `main_is_a_sheet_with_a_rounded_corner` (S-VI-19)
  - Then rewrite the old pins the inventory lists for the grid, the title bar, the sidebar, the status bar and the
    palette.
- [x] **Verify:**
  - `npm --prefix ui test -- src/app src/features/tabs src/features/sidebar src/features/statusbar src/features/needs src/features/palette src/features/settings src/features/background src/spec.test.tsx`
  - the full UI gate
  - shots at 1440×900, 1280×720 and 960×600, dark and light, vi and en, next to demo 3

**Benchmark:**
- Finder, Mail and Xcode on Sonoma: the sidebar runs to the top, and the content is a sheet.
- Safari: tab pills.
- Linear: one selection fill, no marks.

---

> VERIFIED NOTE (02/12/2026, CEO R1 approved product `3d824bf5`, review `work/reviews/M20-T30-review-r1.md`; test-only closure authorized BOARD 16:55-16:58): full-height sidebar/logo, pill tabs, regular selected rows, data typography, needs pills, palette and shared Settings segments follow demo 3. Isolated RED: 18 assertions before product; Details canvas and browser overlap/bounds REDs also recorded. Task Verify: 103 files / 1427 tests PASS; final background/scale: 3 / 68 PASS. Full UI gate on `3d824bf5`: version, 18 scripts, TRACE and typecheck PASS; 338/341 files and 4059/4063 tests PASS, with exactly four obsolete segmented-skin pins. CEO approved updating those pins without a fresh lane gate; final primitives/fields/Windows/Settings run: 36 files / 604 tests PASS. All 84 FakeApi Edge images personally viewed (1440/1280/960, dark/light, vi/en, menu, long title, focus, forced colours, rail, Details, palette, Settings, wallpaper, empty/loading/error); scripted geometry, all seven status actions and zero JS errors verified. No new product edit after review. Final full UI/docs gate belongs to CEO on the merge result. Native window dragging, IME and screen-reader behaviour remain unverified. T20 retains N5 and the whole light/background/small-window sweep; review N1 (Settings search selection fill) belongs there.

> NOTE (user 02/12/2026 17:06, CEO fix after merge): "tabs the same width, shrinking together when many, with a line
> between tabs". The width rule already gave every tab 186 px shrinking alike to 120 px, but transparent inactive
> tabs showed only their titles, so they read as uneven and ran together. `tabs.css` adds a 1px `--separator` line in
> the gap before every tab but the first (a border, so forced colours keep it), hidden beside the selected or hovered
> tab. Test `tabs_share_one_width_and_a_line_separates_neighbours` (S-SH-4); S-SH-4 says it. The same commit drops
> the S-VI-4 accepted-gap line that the T30 closure removed (lost in the CEO's ROADMAP conflict merge).

### Task M20-T31 (U): Mac look, chat (header, transcript, composer, context line)

**Files:**
- Chat CSS: `ui/src/features/chat/chat.css`, `composer.css`, `toolbar.css`, `permission.css`.
- Chat components: `MessageBubble.tsx`, `Composer.tsx`, `ModeChip.tsx`, `AgentControls.tsx`.
- Shared pieces: `ui/src/ui/PromptLine.tsx`, `PromptLine.css`, and `ui/src/ui/Icon.tsx` (new icons only).
- Their tests:
  - `ChatView.test.tsx`, `Transcript.look07.test.tsx`;
  - `Composer.look08.test.tsx`, `Composer.test.tsx`;
  - `ChatHeader.look09.test.tsx`, `PermissionCard.look08.test.tsx`, `AgentControls.test.tsx`;
  - `PromptLine.test.tsx`, and `CreateWorktreeDialog.look13.test.tsx` (the preview assertion only);
  - `ChatSettings.test.tsx`, `TaskCard.test.tsx`.

**Depends:** T29 MERGED.

**Interfaces:**
- **Header (S-VI-10):**
  - `.th` is `600 14px/20px` with `letter-spacing: -.005em`.
  - `.cst`, `.ch-dev` and the needs timer use `var(--font-data)`, tabular.
- **User message (S-CH-2):**
  - `.tr-row.mine` is `justify-content: flex-end`.
  - `.bub` is `width: fit-content`, `max-width: 78%`, `border-radius: var(--radius-bubble)`, padding 10px 16px, on
    `--chat-user-bg`, with no border.
  - `.prompt-mark` is removed (S-VI-4).
- **Prose:** unchanged. The line-height stays size + 8px, so 22px at 14px.
- **Cards:**
  - `.tr-tools`: radius 12, `--card`, 1px `--border`. The header command stays mono 400 12px.
  - Inline code `.md code`: mono 400 12px on `--code-surface`, radius 4.
  - `.turn-receipt`: `var(--font-data)` 11px, tabular.
  - The permission card: radius 12 on `--need-surface`.
- **Composer:**
  - `.compose`: radius `var(--radius-xl)`, on `--composer-bg`, 1px `--border`, `--composer-shadow`. The focus halo
    stays.
  - `.compose-mark` is removed.
  - Chips that open a menu become pop-up buttons: 24px, radius 8, on `--fill`, 400 12px, with a 12px
    `chevrons-up-down` icon after the label. Icon.tsx gains the icon if it is missing.
  - The stop button: 30px, `border-radius: 50%`.
- **Context line (S-VI-5, `PromptLine`):**
  - three items, each with its icon: host (`monitor`, or `server` for a remote host), folder (`folder`), branch
    (`git-branch`);
  - gap 14px, `400 12px/20px var(--font-data)`, in `--meta-foreground`;
  - no visible "·", and no bottom border inside the composer;
  - the right side is as before;
  - the accessible name keeps "host · folder · branch";
  - the same component still serves Terminal (T32 styles its frame) and New session.

- [x] **Failing tests:**
  - `user_message_is_a_right_bubble_without_mark` (S-CH-2, S-VI-4)
  - `composer_has_no_caret_and_a_soft_frame` (S-VI-19)
  - `context_line_shows_icons_in_the_data_font` (S-VI-5)
  - `menu_chips_show_an_up_down_chevron` (S-VI-19)
  - `stop_is_round` (S-VI-19)
  - `receipt_uses_tabular_data_font` (S-VI-3)
  - Then rewrite the old pins for the header, the transcript and the composer.
- [x] **Verify:**
  - `npm --prefix ui test -- src/features/chat src/ui/PromptLine.test.tsx src/features/create`
  - the full UI gate
  - shots of Chat while working, Chat with a permission request, and New session, in T30's set

**Benchmark:**
- Messages and ChatGPT for macOS: bubbles on the right, a soft composer.
- Xcode: pop-up buttons.
- Linear: tabular data.

---

### Task M20-T32 (U): Mac look, terminal, Details, split view, data panes

**Files:**
- Tokens: `ui/src/styles/tokens.css` (the `--terminal-*` lines only) and the terminal part of `tokens.test.ts`
  (`:132-150`).
- Terminal: `ui/src/features/terminal/theme.ts`, `terminal.css`.
- Details: `ui/src/features/details/details.css`.
  - The duplicate `.details` look in `layout.css` is one rule. T30 removes it if it merges first. Otherwise T32 removes
    it after T30 is MERGED.
- Split view and strings:
  - `ui/src/features/grid/grid.css`, `GridPane.tsx`;
  - `ui/src/i18n/settings/look12.{vi,en}.ts` (`look12.reply`);
  - `ui/src/i18n/chevron.test.ts`: drop the `look12.reply` exception.
- Data font: the switch in `changes.css`, `files.css`, and the settings-pane CSS that shows paths (`.disk-path`,
  `.shortcuts-file-path`, `.ap-repos li`). Code and commands stay mono.
- Their tests:
  - `TerminalView.look10.test.tsx`, `TerminalView.test.tsx`;
  - `DetailsPane*.test.tsx`;
  - `GridPane.look12.test.tsx`, `SplitView.test.tsx`;
  - the `HostTerminal` tests, if touched.

**Depends:** T29 and qa-batch-1 (which adds `chevron.test.ts`), both MERGED.

**Interfaces:**
- **Terminal (S-VI-7 amended):**
  - The terminal follows the theme:
    - dark: `--terminal-bg` `#111113`, `--terminal-fg` `#d9d9d9`;
    - light: `#ffffff` and `#1d1d1f`.
  - `--terminal-selection` is defined in both themes (Appendix G).
  - `terminalTheme()` picks the ANSI palette by `data-theme`: Appendix A's when dark, Appendix G's when light.
  - The 4.5:1 floor of S-VI-16 stays, and the user's `color_overrides` still win.
  - *Not chosen:* a setting that keeps the terminal dark in the light theme. Add it only if users ask.
- **The line under the terminal:** `.term-line` sits on `--terminal-bg`, so it joins the terminal as the demo's
  `.tfoot` does. Its text is `var(--font-data)` 11px.
- **Details:**
  - `.details` is on `--background`, with a 1px `--border` line on the left.
  - The tab switcher keeps its tablist markup and takes the `.segmented` look: centred, in a 48px row.
  - `.dt-mono` and `.dt-path` use `var(--font-data)` for paths and branches. The commit text stays sans.
- **Split view:**
  - No "›" on a pane. The selected pane keeps the cyan ring (S-VI-11).
  - `look12.reply` becomes "Trả lời…" / "Reply…".
  - The pane chips' times use `var(--font-data)`.

- [x] **Failing tests:**
  - `terminal_follows_the_theme` (S-VI-7): both themes, and with overrides
  - `light_ansi_palette_meets_the_floor` (S-VI-16)
  - `details_tabs_are_a_centred_segmented_control` (S-VI-19)
  - `split_pane_selection_is_the_ring_only` (S-VI-11)
  - `no_dictionary_value_has_a_chevron` (S-VI-4): the exception is gone
  - Then rewrite the old pins for the terminal, the Details pane and the split view.
- [x] **Verify:**
  - `npm --prefix ui test -- src/features/terminal src/features/details src/features/grid src/i18n src/styles/tokens.test.ts`
  - the full UI gate
  - shots of Terminal, Split view, Details (Thay đổi and Chi tiết) and Database, dark and light

> NOTE (CEO 16:58): The duplicate `.details` look in `layout.css` and the final Details shots after T30 MERGED
> are carried to CXC's first item next session as `fix(M20-T32)`. After both merges the duplicate rules hold the
> same `--background` and left `--border` values, so this carry changes nothing visible.
>
> Verification (02/12/2026): the pre-review UI gate passed 341 files / 4061 tests, 18 script tests, typecheck,
> version and traceability. The cursor-text correction passed all 144 terminal tests in 10 files after RED.
> The first 42 FakeApi screenshots were measured and individually viewed; final Details images remain carried above.
>
> NOTE (W3, 02/12/2026), `fix(M20-T32)`, branch `fix/m20-t32-details-duplicate`: the carried item is done. The `.details` rule of
> `layout.css` no longer repeats the background or the left border. `details.css` owns both; `layout.css` keeps the grid cell,
> `min-height`, `overflow` and T30's top line, and the floating rule is untouched. `details_look_has_one_owner` (S-VI-19) went
> RED on the repeated background and GREEN after the change; putting `border-left` back alone turns it red again.
> Shots of Chi tiết, Thay đổi and Tệp at 1440 and 960, dark and light, vi and en, before and after the change (24 pairs):
> the pane's own picture is byte-identical in all 24, and its computed fill and lines equal the tokens in every one (also in
> the shape of the error fallback). The full pages differ by 184 to 726 px each, all of it outside the pane; in the two pairs
> traced cell by cell the differences sit on the animated state glyphs and the composer's running timer.
> Targeted run: 61 files, 912 tests, typecheck clean.

**Benchmark:**
- Terminal.app and VS Code: the terminal follows the theme.
- Xcode: the inspector's segmented control.

---

### Task M20-T20 (U): Light theme, background image, small windows (rewritten 02/12/2026 for the Mac look)

**Files:**
- `ui/src/features/background/*` (the scrim) and their tests;
- `ui/src/a11y.test.tsx`;
- any CSS file with a light-only or small-window defect found in this pass. Its owner task has merged by then; name the
  file in the commit message.

**Depends:** T29, T30, T31 and T32.

**Interfaces:**
- **Light pass:** every screen of Appendix E in light, at 1440×900, against demo 3's light skin.
- **Background image** (ordered 18/11/2026; kept):
  - A scrim keeps the text of every panel, the sheet included, at 4.5:1 or better over a white image and over a black
    image.
  - The existing `bg-panel` formulas and the user's transparency limit stay. The default `bg-alpha` values are dark 93
    %, light 97 %.
- **960×600 (S-VI-9):**
  - nothing scrolls sideways;
  - the narrow-sidebar rule and the Details overlay rule agree with the new grid;
  - the composer budget still holds.

> NOTE (CEO review of M20-T27, 02/12/2026, N5): at 960 px the selected tab sits at its 120 px minimum, so its title reads
> "Phiên …" (the tooltip has the full title). This pass decides between a larger minimum for the selected tab and
> dropping the agent icon below 140 px.

**Execution plan (W3, 02/12/2026).** Measured on main 32b239d4 with FakeApi (pictures in
`agent-console-files/screenshots/2026-12-02/m20-t20-n5/`, scripts in the dossier `work/w3/`). No code is written before the CEO's
ruling; the two items marked RULING ask for one.

1. **Measure first (no code).** One picture per Appendix E screen in light at 1440×900 and 960×600, its dark twin beside it, read
   against demo 3 (`chat-light.png`, `terminal-light.png` and the light skin of `demo-3.html`); a DOM probe at 960 for sideways scroll
   and clipped controls. Every defect is listed with its file and line before a test is written.
2. **Failing tests first**, each run RED for the stated reason (an assertion, not a compile error).
3. **The smallest root fix per test**, in the owner's file; the commit message names every file outside the Files list.
4. **Closure:** the full set of Appendix E pictures, three self-reviews, CEO review, VERIFIED NOTE, TRACE.

**Found while preparing (measured; every item is fixed, see the NOTE after this list).**

- **N5, the selected tab (RULING).** At 960 the strip can be at most 485 px wide in vi (450 in en). 2 tabs are 168 px, 3 tabs 160 (149 in
  en); from the 4th every tab is at the 120 px minimum and the strip scrolls. At 1440 the same holds with 8 tabs (strip 700 px, 665 in
  en). A tab at 120 px leaves the selected title 40 px: 120 − 20 padding − 24 for the state glyph and the agent icon − 12 gaps − 24
  kept for the ×. In the tab's font (12px Inter) "Phiên mới" is 55.7 px wide, "New session" 72.2, "TICKET-12" 59.6 and
  "Sửa lỗi đơn hàng" 94.9, so "Phiên mới" reads "Phiên…".
  - **A. A larger minimum for the selected tab only: rejected.** S-SH-4 says every tab has the same width (the user's 02/12 request),
    so a selected tab that grows would move its neighbours.
  - **B. Below 140 px every tab hides its agent icon (recommended).** The rule is the same for all tabs, the minimum stays 120 px and
    the strip holds as many tabs as today. The selected title gets 60 px (the others 84): "Phiên mới" fits whole, "New session"
    reads "New sess…", longer titles are still cut. S-SH-4's list reads "state glyph, agent icon (hidden below 140 px), title, and ×".
    Test: `session_tab_hides_the_agent_icon_below_140px` (a container query on the tab).
  - **C. A minimum of 140 px for all tabs.** The selected title also gets 60 px and the icon stays, but the strip scrolls one tab
    earlier (at 1440, with a strip of 665 to 700 px: 4 tabs fit, not 5).
  - A room of 80 px (the title "Sửa lỗi đơn" needs about that) takes tabs of 160 px: 3 tabs at 960 in vi, 2 in en. Neither B nor C
    gets there; it is the trade between title length and the number of tabs, and it stays the user's.
- **S-GL-9: the Mac fills are not among the contrast pairs (RULING).** S-GL-9 names "selected, hovered and tinted rows", but the
  `SURFACES` list of `a11y.test.tsx` has no `--selection-fill`, `--tab-on`, `--segment-on` or `--field` (`--fill` is covered through
  `--hover-fill`, which has its value). From `tokens.css`: dark, `--muted-foreground` / `--meta-foreground` on `--selection-fill` 3.51 /
  3.52, on `--segment-on` 3.40 / 3.41, on `--tab-on` 4.38 / 4.39; light, `--meta-foreground` on `--selection-fill` 4.20. Every other
  pair is 4.5 or more. A real case: the time of the selected sidebar row is `--muted-foreground` on `--selection-fill`
  (`cards.css:25`, 3.51:1 in dark). The RED run lists the other texts drawn on these fills.
  - **Proposal (a):** add the four fills to `SURFACES`, run RED to list the failing pairs, then draw the secondary text of a selected row
    in `--foreground` (6.48 dark, 10.51 light). No token changes: Appendix G stays.
  - **(b)** One new token for secondary text on the selection fill (about `#bfc1c8` dark, 4.9:1, and `#4d5057` light, 5.5:1): it keeps the
    two levels of demo 3 and adds a line to Appendix G.
  - *Not chosen:* lifting `--muted-foreground` and `--meta-foreground` in dark: it changes every secondary text, not the few places that fail.
- **Wallpaper.** `scrim_keeps_text_contrast_on_white_and_black_images` takes the existing S-BG-5 loop (theme × plate × black and white
  pixel) and adds, on each plate, the opaque fills that sit on it. They do not depend on the image, so they fail with the same pairs
  as above. The plates, the `bg-panel` formulas, the 93 / 97 % defaults and the transparency limit stay.
- **Files filter (S-VI-9, found in the Details shots).** The search icon sits on the first letter of the placeholder in all four
  variants. `.input[type="search"]` (`ui/primitives.css:111`, specificity 0,2,0, `padding-inline`) outranks `.fl-search input`
  (`files/files.css:7`, 0,1,1, `padding-left: 28px`). Fix in `files.css`; the pass looks for the same pattern in the other fields
  that carry an icon (Settings search, palette, sidebar filter). Test: a CSS pin that the field's left padding rule is not outranked.
- **960 rail (S-VI-9).** In the collapsed rail the count badges overlap the icon or the monogram next to them (the needs-you pill at
  the top, the project counts "1" and "2"): `sidebar.css:168` sets `top: 0; right: 0; width: 32px`. Fix in `sidebar.css`: a small
  badge on the corner. Test: a CSS pin.
- **N1.** `.settings-search-result[aria-selected="true"]` still fills with `--sidebar-accent`: it becomes `--selection-fill`.

> NOTE (W3, 02/12/2026): T20 is done. Every item was RED first; each RED commit holds its failing assertion. Pictures: `agent-console-files/screenshots/2026-12-02/m20-t20-final/`,
> the whole of Appendix E (68 screen-and-size pairs × 2 themes × 2 languages = 272; 0 page errors, 0 console errors) with `probe.jsonl`, which holds for each picture: how far the page
> scrolls sideways, every box that scrolls sideways, the controls and text fields that are cut, text cut without an ellipsis, text under 4.5:1 over an opaque layer, the rail's badges and the
> composer's height.
> - **S-GL-9 (ruling a).** The Mac fills are not appended to `SURFACES`: no pair of muted ink on `--selection-fill` can pass (3.51:1) however the CSS is written, so a literal
>   `SURFACES` entry could never go GREEN. `a11y.test.tsx` models them per ink drawn on them instead (`MAC_PAIRS`, `SELECTED_ROW_TEXT`, `ACCEPTED_GLYPHS`). RED 169034ef ("… 3.51:1, needs
>   4.5:1"; light badges 4.19–4.24) → GREEN 81d26ec1: on a selected fill all text is `--foreground` (session card and its badges, palette row, Settings search result, Needs-you current
>   row). N1 done. W3 recorded five state-glyph contrast gaps (light needs-you 2.81, sleeping 2.82; dark failed 2.74, sleeping 2.36 and 2.94). CEO rejected those gaps on 03/12; the contextual ink fix and proof below supersede this finding.
> - **Background image (S-BG-5).** RED 9f473cad → GREEN f0aa1ff5: with a picture on, `--sidebar-accent` is opaque (`--hover-fill`); the see-through tint lay on the picture too. The plates,
>   the `bg-panel` formulas, the 93 / 97 % defaults and the limit are unchanged. Not covered: the pressed fill `--active-fill` over a picture.
> - **N5 = B (S-SH-4).** RED 5b2cfedb → GREEN 37755bdc: below 140 px every tab hides its agent icon; the tooltip and the accessible name are "title · agent". A container query removes the
>   tab's content width, which would have shrunk the strip to 120 px tabs, so `contain-intrinsic-inline-size: 186px` keeps what a tab asks of the strip: with room every tab is 186 px (before:
>   as wide as its content, up to 186); a full strip is unchanged. SPEC S-SH-4 says so.
> - **Found by the pass, each RED first.** The Files filter's icon sat on its text (bc76ae17 → c984ac53). In the rail the count badges covered their icon (9c542397 → 802321c3); that fix
>   cut the first row's badge and let the list scroll sideways by 6 px (36 px of room, 42 of content, measured), so the list takes back the rail's padding (4e7f3616 → 0a0e59a7). The dot in a turn
>   receipt was `--separator`, 1.57:1 light and 1.45:1 dark on the card (→ 0b7a56e5; the dot now takes the receipt's ink). The Create dialog's "Nâng cao" toggle was pulled 10 px out of the body and cut: the old "text on the label edge" pin
>   was written for a transparent ghost button, which now draws `--fill` (→ 309a24d4). The font picker's switch beside its field left 127 px in Vietnamese and "JetBrains Mono" read "JetBrains
>   Monc" (ba80049b → c223a104).
> - **960×600 (S-VI-9), probe over all 272 pictures.** No page scrolls sideways at 1440, 1280 or 960; the only box that did, the rail's list, is fixed (the database result grid scrolls inside its
>   own frame, as a grid does); no control is cut and no text is cut without an ellipsis (the About page's long data-folder path is an input that ends in one); no text on an opaque layer is under
>   4.5:1 (0 entries); the composer is 128 px at every chat size (the budget); the rail's badges cover 5–9 % of their icon (the test allows 15 %) and stay inside the 60 px rail. The Settings
>   search and the palette field keep their text clear of their icons.
> - **Noticed, not changed.** A selected "branch-only" card shows its redundant branch on the title's line and gives it half the width ("Đẩy n…"): `cards.css:44-46`, both themes, older than M20.

- [x] **Failing tests** (`// S-VI-9`, `// S-GL-9`):
  - `scrim_keeps_text_contrast_on_white_and_black_images`, in both themes;
  - PAIRS for the light tints over an image.
- [x] **Verify:**
  - `npm --prefix ui test -- src/features/background src/a11y.test.tsx`
  - `npm run check`
  - the full screenshot set of Appendix E, next to demo 3

> VERIFIED NOTE (CXB, 03/12/2026): code `ec543e2b`, CEO APPROVED round 1 (`work/reviews/M20-T20-review-r1.md`). Fresh UI-only gate: 341/341 tracked files, 4095 tests, 18 script checks, typecheck, version and TRACE all PASS (`work/cxb/t20-final-ui-gate.log`). The full merge gate belongs to CEO; no Rust or real agent ran in this lane.
> - Every one of 396 final FakeApi images was viewed beside demo 3: 332 Appendix E/state frames, 40 five-state frames, 16 pressed-picture frames and 8 focus frames, in `agent-console-files/screenshots/03-12/M20/T20/`. Both themes/languages, 1440x900 and 960x600, plus relevant 1280x720 views, empty/loading/error/long text, all Settings panes and forced colours are covered. The viewed ledger and manifests are in `work/cxb/`; invalid harness captures were replaced and excluded.
> - Two additional contrast defects, each RED first: `10bc7e04` → `39bdea35` makes the picture's pressed fill opaque using the existing hover fill; `ed597129` → `ec543e2b` strengthens only attention, failed and sleeping marks on selected cards/tabs with the same state hue mixed with foreground. All 80 browser-measured selected marks hold at least 3.15:1; forced-colour CanvasText still wins. Appendix G fills, base glyphs, plate formulas and 93/97% defaults stay as specified. The old five-gap acceptance and pressed-fill exclusion above are superseded.
> - The four CEO rulings are pinned: N5=B hides the agent icon below 140px and names the agent in the tooltip/access name; actual selected-row ink holds 4.5:1; the Files filter clears its icon; rail badges stay inside 60px and overlap only 5–9% of the icon. Removing the selected-text override reproduces 3.51:1, then byte-restoration and the full gate pass. `MAC_PAIRS`/`SELECTED_ROW_TEXT` cover actual ink; the selected-glyph test now reads CSS ink and accepts no low pair.
> - Browser probes: 0 page/console errors, 0 page horizontal overflow, 0 unallowed clipping and 0 low-contrast text flags, including pressed white/black pictures. Database results scroll only inside their grid. Composer height remains 128px. Keyboard focus/return, dialog Tab trap, synthetic IME no-send, Shift+Enter newline and reduced motion PASS in eight variants. Three code/wording/UX self-reviews are recorded in `work/cxb/M20-T20-dev.md`.
> - Native IME, screen-reader speech, real PTY/agent/backend and performance were not checked. The existing branch-only title truncation and CXC's Details followup are outside T20. Details moving to the title bar is T33. No new dependency.

**Benchmark:** macOS Sonoma in light (Finder, Notes) keeps the same structure as in dark.

---


### Task M20-T33 (U): The Details toggle moves to the title bar (added 03/12/2026)

> Asked by the user on 02/12/2026 21:42, with a picture of the reference app's title bar: an icon-only toggle at the
> right end, left of the window controls, that opens and collapses the right pane. CEO decision 03/12/2026 (the user
> delegated the choice): it ships in 0.3.0, and the toggle is **disabled, not hidden**, while no chat session is open, so
> the group never shifts. Draft by W3 (02/12/2026), kept here.

**Files:**
- `ui/src/features/bar/DetailsToggle.tsx` (new), modelled on `SidebarToggle.tsx`, and its test;
- `ui/src/ui/Icon.tsx`: `sidebarRight` (outlined rectangle, divider at x = 15) and `sidebarRightOn` (the strip
  x 15..21 filled);
- `ui/src/app/TitleBar.tsx` and `ui/src/app/titlebar.css` (spacing; the Command pill keeps its 8 px);
- `ui/src/features/chat/ChatHeader.tsx` (`:159-164`) and `chat.css`: the header's Details button and
  `.ch-details[aria-pressed="true"]` go (`.ch-details` stays: it is the class of every header action);
- the tests that clicked the header's button: `ChatView.test.tsx` (`["Cho ngủ", "Chi tiết"]` → `["Cho ngủ"]`),
  `DetailsPane.test.tsx`, `ChatHeader.look09.test.tsx`, `P3Shell.test.tsx`, `changesShortcut.test.tsx` (each checked;
  the commit names them with the reason);
- `docs/product/SPEC.md`: S-SH-1 lists the toggle; S-CH-1 drops "Details toggle" from the header buttons, and so does
  the header line near `SPEC.md:665`; S-DT-2 says the pane opens and collapses from the title bar.

**Depends:** T20 merged (same title bar and theme files).

**Interfaces:**
- Accessible name and tooltip: `t("chat.details")` ("Chi tiết" / "Details"), so `getByRole("button", { name: "Chi tiết" })`
  keeps working wherever the title bar is mounted.
- `aria-pressed` = the pane is showing (`showDetails` in `App.tsx:201`: `detailsOpen && view === "chat"` with a session
  open), not the raw `detailsOpen`.
- Click → `useUi.getState().setDetailsOpen(!detailsOpen)`.
- Disabled when no chat session is open (split view, database, home).

- [x] **Failing tests** (`// S-SH-1`, `// S-CH-1`, `// S-DT-2`), each RED for its stated reason:
  - `details_toggle_sits_between_the_command_pill_and_the_window_controls` (DOM order in `.titlebar`);
  - `details_toggle_opens_and_collapses_the_pane` (click flips `detailsOpen`, `aria-pressed` follows, the pane mounts
    and unmounts);
  - `details_toggle_is_disabled_without_an_open_chat_session`;
  - `chat_header_has_no_details_button`.
- [x] **Code** as in Files and Interfaces; no new dependency.
- [x] **Spec and traceability:** the SPEC lines above, then `node scripts/traceability.mjs` and `--check`.
- [x] **Verify:**
  - `npm --prefix ui test`, `npm --prefix ui run typecheck`, `npm run check`;
  - pictures on the lane's own Vite port: chat with the pane open and closed, a view without a session (toggle
    disabled), 1440×900 and 960×600, dark and light, vi and en; every picture viewed.

> VERIFIED (03/12/2026, CEO APPROVED round 1): the four required assertions failed before code in `1f5c0368`,
> then passed with `a261f65f`; T20 `a59adcaf` integrated cleanly as `2caac783`. The approved UI/docs-only gate
> replaces `npm run check` for this lane: 342/342 UI files, 4099/4099 tests, 18 script checks, typecheck, version
> and TRACE (336 requirements, 0 missing) PASS. All 56 pictures (seven states, two sizes, both themes/languages)
> individually viewed against demo 3; fixed toggle geometry, tooltips, keyboard/forced-color focus and overlay
> Escape/composing-Escape verified. Native IME, screen-reader audio, Tauri window dragging and Rust not run.
> Generated TRACE refreshed after approval; no accepted gap exists for S-SH-1, S-CH-1 or S-DT-2. CEO merge gate pending.

Not in scope unless asked: a palette or ··· action "Ẩn / hiện chi tiết", a keyboard shortcut.

---

### Task M20-T21: Close the milestone

- QA1 (02/12/2026): QA-01 (m20/qa1-chevrons)
- QA2 (03/12/2026): QA-02, QA-03 (m20/qa2-overlay-placeholder)

**Files:** `docs/product/TRACEABILITY.md`, `docs/plans/ROADMAP.md`, `docs/design/DESIGN_SYSTEM.md` (C10 after-images), the M18 and M21 plan files (NOTEs only), this plan.

> NOTE (02/12/2026): the mocks are now demo 3 (`docs/design/identity/mac/`, S-VI-19, "The Mac look" above); B3/B4 are history.

> NOTE (03/12/2026, T21 closure): Appendix E evidence is outside the repo at `Desktop\agent-console-files\screenshots\03-12\M20\T21\`: 442 pictures on base `2ad170e5`, with `comparison.html` beside the demo 3 mocks. The main screens cover 1440×900, 1280×720 and 960×600, light/dark and vi/en; all 20 Settings panes have top/bottom captures where needed. CEO accepted the pictures and scores at 12:39. QA2 re-shots at `Desktop\agent-console-files\screenshots\03-12\M20\QA2\` add 36 before/after/field pictures and their own `comparison.html`; QA2 merged in `3ac75605`. The eight differences from demo 3 are:
>
> 1. The app has more title-bar actions and session tabs than the mock; T33 puts Details beside the window controls instead of in the chat header (`chat-working-dark-vi-1440x900.png`).
> 2. The right user bubble, rounded sheet and interface-font metadata follow the Mac direction; the fixture has denser text and different tool cards (`chat-working-light-en-1440x900.png`).
> 3. The sidebar becomes a rail at 960; Details docks at 1440 and overlays chat at 1280/960, whereas the mock shows it docked (`details-facts-light-en-960x600.png`).
> 4. Terminal follows the theme with fake shell output; Split uses fewer columns as space narrows, and Database has its own tree/editor/results layout (`terminal-light-en-960x600.png`, `split-dark-vi-1280x720.png`, `db-result-light-en-960x600.png`).
> 5. Permission, palette, New session and needs-you states use the same tokens but have no matching Mac mock; needs-you sits at the status bar's right (`chat-permission-light-vi-960x600.png`, `palette-dark-en-960x600.png`).
> 6. Wallpaper adds a light tint absent from the mock. QA2 makes floating Details opaque so chat no longer shows through, while keeping the docked plate; see QA2's before/after `wallpaper-light-en-960x600.png` (the T21 wallpaper pictures preserve the earlier state).
> 7. Settings uses a full-page navigation/content layout and more grouped rows, with no dedicated Mac Settings mock; QA2 also shortens both English root-path hints (`settings-general-light-en-960x600.png`, `settings-git-light-en-960x600.png`; corrected fields are in QA2).
> 8. Session titles, accounts, storage, versions, elapsed times and transcript language come from FakeApi and differ from the mock; they prove neither native behaviour nor a release version (`settings-about-light-en-960x600.png`).
>
> C1 (26/11) → now, out of 10: these are a reviewer's scores on FakeApi data, accepted by the CEO, not measurements of native behaviour or performance:
>
> - Layout: 7 → 8 — clearer chrome, compact composer and responsive rail/Details; the live UI remains denser than the mock (`chat-working-dark-vi-1440x900.png`).
> - Colour: 5 → 8.5 — neutral plates, restrained cyan and orange, and a light terminal; QA2 corrects the wallpaper overlay without changing the score (`terminal-light-en-960x600.png`).
> - Settings layout: 5 → 8 — consistent label/help/control groups; long navigation and the shared ledger model's placement remain later work (`settings-repo-c-light-vi-1440x900-bottom.png`).
> - Wording: 6.5 → 8 — clearer consequences and disabled reasons in both languages; some technical terms remain (`settings-session-search-light-en-960x600.png`).
> - Consistency: 5 → 8 — shared type, shapes and controls across screens; watchdog controls still differ (`settings-hosts-dark-en-960x600-bottom.png`).
>
> S-VI-5/10/12's planned gaps are retired using the merged T07/T09/T17/T18 tests. Only two S-VI exceptions remain: S-VI-11 native PTY rendering, IME and screen-reader behaviour were not checked (the existing T12 CEO R2 acceptance); S-VI-15's Codex subagents remain planned in M23-T01 while Claude grouping is covered. The 15 open M18 tasks below receive updated Mac NOTEs plus the three Settings follow-ups after 0.3.0. M21-T04a, T04b and T05c are already ticked in ROADMAP, so need no NOTE; M15 was dropped on 26/11, so needs none. Long Settings pages were captured at their top and bottom; this does not claim every middle row, dropdown or Advanced state was inspected. No new native, screen-reader, IME or performance check is claimed.

- [x] **Screenshots:** the full set of Appendix E, next to the mocks; the differences are listed in the NOTE.
- [x] **Traceability:** S-VI-1..15 are covered except the two explicitly accepted verification/scope gaps named in the NOTE (S-VI-11 and the Codex half of S-VI-15).
- [x] **Later UI tasks:** the 15 open M18 tasks T01..T05, T07, T08, T10, T11, T13–T16, T21 and T22 have NOTEs naming the M20 pieces they must reuse; the M15/M21 exclusions are recorded above.
- [x] **Score:** the C1 scores (layout, colour, settings layout, wording, consistency) are measured again and written in the NOTE.
- [x] **Checks:** COMMON §5 UI/docs gate passes (344 test files, 4103 tests, 18 script tests and typecheck); `node scripts/traceability.mjs --check` passes (336 requirements, zero missing). The CEO owns the merge gate under the UI/docs fast-gate policy; CXC did not run the full Rust `npm run check`.

---

## Appendix A — Tokens (T02)

Mock name → token. Values come from the approved mock template (`mock3/template.html`). Both themes passed S-GL-9 on every surface with the CEO's `contrast.py`; T02 proves the same in `a11y.test.tsx`.

**Surfaces**

| Token | Role | Dark | Light |
|---|---|---|---|
| `--bg-alpha-canvas`, `--bg-alpha-shell`, `--bg-alpha-card` | equal wallpaper plate opacity (S-BG-4/5) | `93%` | `97%` |
| `--chrome` (new) | title bar, status bar | `#0a0b0d` | `#eef0f3` |
| `--sidebar` | sidebar, Details pane, settings nav, DB panel | `#0d0e11` | `#f6f7f9` |
| `--background` | main area | `#101114` | `#ffffff` |
| `--card` | prompt block, cards | `#16181c` | `#f3f4f6` |
| `--popover`, `--dialog-surface` | composer, menus, dialogs, buttons | `#16181c` | `#ffffff` |
| `--code-surface` (new) | tool cards, command blocks, file cards | `#0b0c0f` | `#f7f8fa` |
| `--hover-fill` (= `--secondary`, `--muted`, `--accent`) | hover, chips, monograms | `#1b1d22` | `#eaedf0` |

**Lines and text**

| Token | Role | Dark | Light |
|---|---|---|---|
| `--border` (= `--sidebar-border`, `--menu-border`, `--dialog-border`, `--split-divider`) | lines | `#1f2227` | `#e3e6ea` |
| `--input` (= `--chat-composer-border`) | decorative field and button borders, bar tracks | `#2c3038` | `#d0d5db` |
| `--control-border` | visible checkbox, radio and switch edges (3:1) | `#737373` | `#838383` |
| `--foreground` (and `--card-foreground`, `--popover-foreground`, `--sidebar-foreground`) | text | `#e6e8eb` | `#0f1115` |
| `--muted-foreground` | second text, paths, branches | `#a1a7b1` | `#4a515b` |
| `--meta-foreground` (new) | labels, times, counts, line numbers | `#888f9a` | `#626974` |
| `--separator` (new) | "·" and rules inside mono lines (decorative) | `#3a3f48` | `#c3c8cf` |

**Action and selection (cyan)**

| Token | Role | Dark | Light |
|---|---|---|---|
| `--primary` | primary button, stop button | `#4cc9f0` | `#2bb5e0` |
| `--primary-foreground` | ink on primary | `#04161d` | `#04161d` |
| `--link` | links | `#8adcf6` | `#086c8f` |
| `--selection-mark` (new) | "›", tab underline | `#4cc9f0` | `#086c8f` |
| `--sidebar-accent` | selected row fill | `rgba(76,201,240,.09)` | `rgba(8,108,143,.07)` |
| `--ring` | focus ring, selected pane | `#4cc9f0` | `#086c8f` |
| `--ring-halo` | focus halo | `rgba(76,201,240,.30)` | `rgba(8,108,143,.35)` |

**State**

| Token | Role | Dark | Light |
|---|---|---|---|
| `--agent-working` | spinner, high usage bar | `#f2b84b` | `#9a5d06` |
| `--agent-question` | needs-you glyph | `#ff8a3d` | `#e7570b` |
| `--agent-question-text` | needs-you text | `#ff8a3d` | `#be3f0b` |
| `--need-fill` / `--need-ink` (new) | the one solid "◆ n cần bạn" block | `#ff8a3d` / `#1c0e04` | `#fb923c` / `#1c0e04` |
| `--need-surface` (new) | permission and question cards | `#14110f` | `#fffaf5` |
| `--need-border` / `--need-border-soft` (new) | card border / header rule | `rgba(255,138,61,.50)` / `.35` | `rgba(234,88,12,.45)` / `.30` |
| `--need-track` (new) | countdown track | `rgba(255,138,61,.14)` | `rgba(234,88,12,.14)` |
| `--destructive`, `--destructive-text` | error glyph, danger, error text | `#f45b5b` | `#bc2020` |
| `--destructive-foreground` | ink on a danger fill | `#1f0606` | `#ffffff` |
| `--status-success` | done glyph, `+n`, ✓ | `#3fcf8e` | `#14713a` |
| `--status-warning`, `--status-warning-text` | STAGING tag, warnings | `#f2b84b` | `#9a5d06` |
| `--agent-sleeping` (new) | idle ring | `#6c727d` | `#7b828e` |
| `--diff-add-bg` / `--diff-del-bg` | diff lines | `rgba(63,207,142,.07)` / `rgba(244,91,91,.07)` | `rgba(21,128,61,.08)` / `rgba(220,38,38,.06)` |

**Other**

| Token | Role | Dark | Light |
|---|---|---|---|
| `--kbd-bg` / `--kbd-border` (new) | key caps | `rgba(255,255,255,.06)` / `rgba(255,255,255,.12)` | `rgba(15,17,21,.04)` / `rgba(15,17,21,.14)` |
| `--shadow-floating` | menus, dialogs | `0 10px 30px rgba(0,0,0,.35), inset 0 1px 0 rgba(255,255,255,.035)` | `0 4px 16px rgba(15,17,21,.06)` |
| `--terminal-bg` / `--terminal-fg` | terminal, split-pane tails (both themes) | `#0b0c0f` / `#d7dae0` | same as dark |

**Removed tokens**
- `--unread`: unseen counts as needs you (T02).
- `--status-success-bg` and `--status-success-border`: there are no tinted fills (removed in T19, with their last user).

**Terminal ANSI palette (both themes)**

| Colour | Normal | Bright |
|---|---|---|
| black | `#16181c` | `#6b717c` |
| red | `#f26d6d` | `#f26d6d` |
| green | `#4fd08f` | `#4fd08f` |
| yellow | `#f2c25b` | `#f2c25b` |
| blue | `#6cb6ff` | `#6cb6ff` |
| magenta | `#c9a7ff` | `#c9a7ff` |
| cyan | `#4cc9f0` | `#4cc9f0` |
| white | `#d7dae0` | `#f3f4f6` |

- Cursor: `#d7dae0`.
- Selection: `rgba(76,201,240,.25)`.

**Pairs that must pass**

At 4.5:1:
- `--foreground`, `--muted-foreground`, `--meta-foreground`, `--link`, `--destructive-text`, `--agent-question-text` and `--status-warning-text`;
- on `--background`, `--sidebar`, `--card`, `--popover`, `--code-surface`, `--hover-fill`, `--sidebar-accent` over `--sidebar`, `--need-surface` and `--chrome`;
- `--primary-foreground` on `--primary`;
- `--need-ink` on `--need-fill`.

At 3:1:
- `--ring`, `--selection-mark` and every glyph colour on the same surfaces.

## Appendix B — Glossary (T01; T00 copies it to `docs/design/GLOSSARY.md`, which is then the source of truth)

| Concept | Use | Do not use |
|---|---|---|
| session | phiên | worktree (only for the Git folder), phiên agent |
| state: working | Đang chạy | Đang làm |
| state: needs you (umbrella: queue, counts) | Cần bạn | đang chờ bạn |
| state labels | Đang khởi chạy, Đang chạy, Cần cho phép, Chờ bạn, Lỗi, Xong, Đang ngủ, Đã thoát, Mất kết nối | Đang khởi động (for a session), Cần quyền |
| permission mode | Chế độ quyền | Quyền thực thi, Chế độ khởi động, chế độ khởi chạy, bắt đầu ở chế độ |
| repository | repo | kho mã, kho Git |
| host | máy; SSH: máy chủ SSH | máy chủ (alone), máy chủ cục bộ |
| app, file | ứng dụng, tệp | app, file |
| merge, push, commit | merge, push, commit | gộp, đẩy |
| model | model | mô hình |
| session kind | Chat, Terminal | Tin nhắn, Trò chuyện (as a kind) |
| install | cài | cài đặt (reserved for Settings) |
| launch (a program) | khởi chạy | khởi động (reserved for machines) |
| conversation | cuộc trò chuyện | – |
| theme | chủ đề | – |
| first prompt | tin nhắn đầu tiên | – |
| the app's own data | dữ liệu của ứng dụng | cơ sở dữ liệu (reserved for the Database feature) |
| branch | nhánh | branch |
| ticket, quy tắc | unchanged | – |
| the app's name | Termplex (from `APP_NAME`, T01b) | Agent Console |
| restart (a machine, WSL, the app, an agent) | Khởi động lại | Chạy lại |
| collapse a long block | Thu gọn (its pair: Hiện đầy đủ) | Ẩn bớt |
| compact the app's data (Settings › Nâng cao) | Thu gọn dữ liệu, as Access's “Thu gọn và Sửa chữa” | Thu gọn cơ sở dữ liệu |

**Format rules**
- Use new-style tone marks: huỷ, xoá, tuỳ, khoẻ, thuỷ, khoá.
- Use “ ” quotes.
- Write key combos as `Ctrl+K` and `Ctrl+Shift+G`.
- Use 4.000 and 0,09 through the formatters.
- Use "Đặt lại" for reset; never "Khôi phục".

**Strings to change first** (C1)

| Key | Now | New |
|---|---|---|
| `create.title` | Tạo worktree | Phiên mới |
| `create.modeMessages` | Tin nhắn | Chat |
| `state.working` | Đang làm | Đang chạy |
| `settings.a.permissions` | Quyền thực thi | Chế độ quyền |
| `settings.c.startModes` | Chế độ khởi động | Chế độ quyền mặc định; en: Default permission modes (CEO review r1) |
| `settings.e.closeRunning` | Dừng agent đang chạy | Cho ngủ agent đang chạy |
| `mode.bypass` | Bỏ qua mọi quyền | Bỏ qua kiểm tra quyền |
| `mode.bypass.badge` | Bỏ qua quyền | Không hỏi |
| `mode.accept_edits` | Tự nhận chỉnh sửa | Tự duyệt sửa tệp |
| `changes.discardAria` | Bỏ {path} | Bỏ thay đổi ở {path} |
| `team.stopLead.yes` / `.no` | Có / Không | Dừng cả nhóm / Chỉ dừng phiên chính |
| `session.deleteBranch` | Cũng xoá nhánh {branch} (chỉ khi đã merge) | Xoá luôn nhánh {branch} nếu đã merge |
| `create.branchBusy` | git không cho hai worktree dùng chung một nhánh: … | Nhánh {branch} đang checkout ở {path}. Hãy chọn nhánh khác. |
| `notice.cli_missing` | …Cài đặt rồi chọn đường dẫn trong Cài đặt › Agent. | …Hãy cài, hoặc chọn đường dẫn trong Cài đặt › Agent. |
| `addProject.asFolder` | Mở như thư mục | Vẫn mở, không dùng Git |
| `create.noParent` | Không có cha | Không có phiên cha |
| `settings.g2.resumeDescription` | Tiếp tục các phiên trò chuyện đang chạy khi đóng ứng dụng. | Mở lại ứng dụng thì chạy tiếp phiên còn dở. |
| `settings.pane.hosts.description` | Máy chủ cục bộ và môi trường đã phát hiện. | Máy này và các máy WSL, SSH, Docker. |
| `settings.pane.general.description` | Lời nhắc cấp quyền và các tuỳ chọn ứng dụng. | Hỏi cấp quyền, xác nhận và mở thư mục. |
| `settings.wc.branchNote` | Nhánh đã gộp được xoá cùng worktree. Nhánh chưa gộp được giữ lại. | Nhánh đã merge bị xoá cùng worktree; nhánh chưa merge được giữ. |
| `settings.g1.branchTemplate` | Mẫu lệnh đặt tên nhánh | Mẫu lời nhắc đặt tên nhánh |
| `settings.bg.panel` | Khung trong suốt hơn | Độ trong suốt của khung; en: Panel transparency (CEO review r0) |
| `settings.bg.dim` | Độ phủ nền | Làm nhạt ảnh |
| `vm21.noSsh` | Tệp cấu hình SSH không có bí danh nào chưa được thêm. | Không còn bí danh SSH nào để thêm. (CEO review r0) |
| `op16.description` | …Bản Thiếu bỏ sót worktree nên không dùng được. | Sao lưu công việc và distro. Bản “Thiếu” bỏ sót worktree nên không dùng được. (CEO review r0) |
| `ub23.ramGb` | RAM tối thiểu (GB) | Ngưỡng cảnh báo RAM (GB) (CEO review r0) |
| `notice.base_refresh_failed` (new) | – | Không cập nhật được nhánh gốc. Phiên này bắt đầu từ bản đang có trên máy. |
| `notice.aim_invalid_problem` (new) | – | Hãy viết vấn đề cần bàn. |
| `notice.aim_invalid_peers` (new) | – | Phòng họp cần cả Claude và Codex. |
| `notice.aim_invalid_round_limit` (new) | – | Số vòng phải từ 1 đến giới hạn trong Cài đặt. |
| `notice.sw_mode_mapped` (new, dormant M15) | – | Đã điều chỉnh chế độ quyền cho agent mới. |
| `notice.sw_resume_failed` (new, dormant M15) | – | Không mở lại được cuộc trò chuyện đã lưu. Agent trước đó vẫn được chọn. |

T01 checks the placeholders of the six new notice keys against the Rust payloads (`worktree.rs:82`, `meeting/model.rs`, `runtime_chat/mod.rs`) before writing the text. CEO correction (27/11): the core sends no base or detail for `base_refresh_failed`; naming the branch needs a core change outside this release. The switch-mode payload has two pipe-delimited modes, but `noticeText` only supports `handle`, so both dormant M15 notices are placeholder-free too.

## Appendix C — Component specs (from the mocks)

Mock sizes that the scale (`scale.test.ts`, C3) does not have are rounded:
- mono 11.5px → 12px;
- 10.5px → 11px;
- 13.5px → 13px;
- 9.5px → 10px.

1. **Primitives.**
   - Radius 6 for controls, 8 for cards and dialogs.
   - `.kbd`: mono 11px, 18px high.
   - `.section-label`: mono 11px/16px, uppercase, .08em, `--meta-foreground`, padding-top 2px.
2. **Glyphs.** 10px in rows, 12px in headers. The ring stroke is 1.5px. The spinner turns once per second.
3. **Title bar.**
   - 40px, `--chrome`, a `--border` line at the bottom.
   - Brand: an 18px tile with "›" (mono 600, `--selection-mark`) on `--hover-fill`, plus the name at 13/600.
   - Command box: 460×28, centred, `--popover`, `--input` border, radius 6; placeholder 12.5px `--meta-foreground`; keys on the right.
4. **Status ledger.**
   - 24px, `--chrome`, a `--border` line at the top, mono 11px `--muted-foreground`.
   - Segments: padding 0 8px, a 12px icon.
   - Usage bar: 36×4, radius 2, track `--input`, fill `--meta-foreground` (`--agent-working` at 80% or more).
   - Need block: `--need-fill`, `--need-ink`, weight 600, padding 0 12px, an 8px ink diamond.
5. **Transcript.**
   - The column is `--chat-max` (46rem).
   - Prompt block: padding 10px 14px, 14/22.
   - Tool card: header 32px, mono 12px; `$` and the command in `--foreground`; counts in `--meta-foreground`.
   - Diff rows: mono 12/20.
   - Receipt and answered lines: mono 11px, `--meta-foreground`; ✓ in `--status-success`; "·" in `--separator`.
6. **Composer.**
   - `--popover`, `--input` border, radius 8.
   - `PromptLine`: 32px, with a `--border` line at the bottom.
   - Input row: at least 48px, padding 12px 14px 0.
   - Toolbar: 40px; chips 24px on `--hover-fill` at 12px; "ngữ cảnh 41%" in mono 12px.
   - Stop button: 30×30, with a 10px `--primary-foreground` square.
   - Hint line: 11px, shown only while typing.
7. **Permission card.**
   - `--need-surface`, `--need-border`, radius 8.
   - Header: 42px with a `--need-border-soft` rule; title 13/600; tool tag mono 11px on `--hover-fill`; time on the right in mono 12px.
   - Command block: margin 12px 14px 0, padding 10px 12px, mono 13/20.
   - Bottom track: 3px.
8. **Session header and Details.**
   - Header: 48px, padding 0 10px 0 20px.
   - Details: tabs 48px; sections padding 16px 0 14px with a `.section-label` heading and a rule; `dl` 88px / 1fr at 13px.
9. **Split view.**
   - Header: 48px; pills 24px.
   - Pane: padding 12px; the "›" sits at left 9px, top 14px.
   - Need block: radius 6.
   - Tail: mono 12/20, 3 lines.
   - Reply: the selected pane has a 32px framed input; the others have one 12.5px `--meta-foreground` line.
10. **Settings.** The structure stays: nav 280px, header 48px, content `--settings-max`. The selected nav item gets "›" and `--sidebar-accent`.
11. **Database.**
    - Panel: 240–360px (default 280, `state/dbWorkspace.ts:18`).
    - Rows: 28px.
    - Environment tag: mono 11px uppercase text.
    - Tree header: 32px.
    - Filter: 28px.
    - Tabs: 32px, underlined.

## Appendix D — SPEC §26 "Identity and layout" (T00 copies this text; SPEC is then the source of truth)

- **S-VI-1** Colour roles.
  - Orange (`--agent-question`, `--need-*`) means only "needs you".
  - Cyan (`--primary`, `--link`, `--selection-mark`, `--ring`) means only the primary action, a link, the selection or the focus.
  - Red, green and amber appear only as small state marks, diff lines, danger controls and warning text.
  - Everything else is grey.
  - No segment, chip or tag has a tinted background, except the one solid "◆ n cần bạn" block.
  - Project colours avoid the state hues and cyan.
- **S-VI-2** Every session state is drawn by `StateGlyph` with a shape, a colour and a label:
  - spinner = working;
  - ◆ = needs you;
  - ✕ = error;
  - ✓ = done;
  - ○ = starting, sleeping, exited, or waiting (seen).

  It is the same everywhere (sidebar, header, split pane, queue, palette, status bar). The shape alone tells the state, so it still reads under forced colours or colour blindness.
- **S-VI-3** Mono.
  - Paths, branches, commands, hosts, times, counts, sizes, tokens and money are mono.
  - Code ligatures are off everywhere.
  - Section labels are mono 11px uppercase with room above for Vietnamese marks (S-GL-11).
  - Prose is Geist.
- **S-VI-4** The "›" marks only these:
  - the logo;
  - the selected row (sidebar session, settings nav, palette option, split pane);
  - the user's prompt in the transcript;
  - the composer caret.
- **S-VI-5** Prompt line.
  - Every session body ends with one mono line "host · folder · branch".
  - In Chat it is the first line of the composer; in Terminal it is under the terminal.
  - Its right side shows the live activity, a state message, or the context use.
  - Every turn ends with a receipt line: duration, commands, files, tokens, and cost when the agent reports it.
- **S-VI-6** Status ledger.
  - The status bar is one mono line of segments.
  - Left: provider usage.
  - Right: keep-awake, then this computer's CPU and RAM, then the S-UX-9 count buttons, then the solid needs-you block.
  - A segment with nothing to show is hidden.
- **S-VI-7** Terminal colours.
  - The terminal is dark in both themes, with the palette of Appendix A.
  - `file:line` in the output of a session on this computer is a link that opens VS Code at that line (Ctrl+click).
- **S-VI-8** Words.
  - The interface uses the terms in `docs/design/GLOSSARY.md`.
  - A test fails on:
    - a banned variant in any Vietnamese string;
    - an old-style tone mark;
    - «» quotes;
    - a key combo not written `Ctrl+K`.
  - Every key the core sends (`"notice.…"`) exists in vi and in en.
- **S-VI-9** Layout budgets at 1440×900.
  - The resting composer is at most 128px tall.
  - The terminal has exactly one bar above it and one line below it.
  - Each host is one 28px row, and the Hosts section collapses.
  - The Details pane opens over the content when the main column would be narrower than 760px.
  - Split view uses fewer columns rather than make a pane narrower than 340px.
  - At 960×600 nothing scrolls sideways.
- **S-VI-10** Session header.
  - One 48px header for Chat and Terminal: glyph, title, mono meta.
  - On the right: "VS Code", the session's dev-server links and the Details toggle.
  - The needs-you text sits in this header, not in a separate band.
  - The Details pane opens on Thay đổi.
- **S-VI-11** Split view.
  - Panes are cells divided by lines.
  - The selected pane is marked "›" with a cyan ring.
  - Only the selected pane frames its reply input; the others show one dim "› Trả lời…" line that becomes the input on focus.
  - A Terminal pane shows its last three lines.
- **S-VI-12** Settings.
  - Groups: Bắt đầu · Ứng dụng · Agent · Git & worktree · Máy & dữ liệu · Giới thiệu · Dự án.
  - No heading repeats its pane title.
  - Every field saves the same way: on change, or on blur/Enter for text.
  - Tools for managing a host (SSH key, WSL distros, backups) live in the host's panel.
  - Agent shows one card per CLI, and Phím tắt is a table.
- **S-VI-13** Database screen.
  - While the screen is open, the app sidebar is a rail, so the screen has one side panel.
  - Environment tags are text only: PROD in red, STAGING in amber, none for dev.
  - The tree's header names the connection, and the filter sits under it.
  - Each empty state offers its action.
  - The SQL editor colours are grey tones only.
- **S-VI-14** The product name (asked 27/11/2026).
  - The app is called **Termplex** everywhere a user sees its name: the window title, the title bar, the installer,
    the Start menu, Apps & features, notifications, dialogs, Settings › Giới thiệu, the diagnostics file and the
    name PostgreSQL shows for its connections.
  - The identifier `com.agentconsole.app` is unchanged, so the data folder, settings and sessions carry over.

**Amendments:**
- S-GL-7: the glyphs of S-VI-2.
- S-CH-1: the header of S-VI-10.
- S-CH-2:
  - the prompt block replaces "user bubbles right";
  - a collapsed tool line names its first command or file;
  - TurnCompleted shows the receipt.
- S-CH-8: key hints only while typing; state messages in the prompt line.
- S-SB-2: one-line host rows, numbers in the tooltip, collapsible.
- S-DT-2: the pane opens on Changes.
- S-SV-3: only the selected pane frames its reply input.
- S-ST-2: the ledger of S-VI-6.
- S-TM-4: plus `file:line` links.
- S-SE-1: the groups of S-VI-12.
- S-UX-9: implemented by M20-T05.

## Appendix E — Screenshot set (T20, T21)

**Main screens.** Each at 1440×900 and 960×600 (and 1280×720 for T05, T08 and T12), in dark and light, in vi and en:
1. Chat while working.
2. Chat with a permission request.
3. Terminal.
4. Split view.
5. Database: empty, with a tree, with a result.
6. Palette.
7. New session.
8. Details: Thay đổi and Chi tiết.
9. The needs-you queue.

**Settings.** Each pane in the T14 order.

**Background image.** One screen with an image, in each theme.

## Appendix F — SPEC §26 amendments for the Mac look (T29 copies this text)

T29 replaces the items below in SPEC §26. Each new text names its date. The amendments of S-CH-2 and S-SH-1 go in the
"Amended by this section" list.

- **S-VI-1** (amended 02/12/2026), one added bullet:
  - The selection fill `--selection-fill` is the only tinted background besides the needs-you block.
- **S-VI-3 Type** (replaced 02/12/2026, the Mac look).
  - **Interface font:** Inter, bundled, at 400.
  - **Heavier weights:**
    - 500 for the primary button and the selected segment;
    - 600 for titles, section labels, counts, badges and the needs-you block.
  - **Mono:** JetBrains Mono at 400, with ligatures off everywhere. It is used only for:
    - code, commands and the terminal;
    - fields where a path or a command is typed.
  - **Data:** paths, branches, hosts, times, counts, sizes, tokens and money use the interface font with tabular
    figures.
  - **Section labels:** 11px semibold, in sentence case, with room above for Vietnamese marks (S-GL-11).
- **S-VI-4** (replaced 02/12/2026). "›" is only the logo's glyph.
  - A selected row has the selection fill: a sidebar row, a settings nav item, a palette option.
  - The selected split pane has the cyan ring.
  - The user's message is a bubble (S-CH-2), and the composer has no caret mark.
  - A settings path in text is written with ">", as in "Cài đặt > Chung".
- **S-VI-5** (amended 02/12/2026). The prompt line becomes the context line.
  - It shows the host, the folder and the branch, each with its icon.
  - It uses the interface font with tabular figures, at 12px in the meta colour.
  - "·" is no longer drawn.
  - Everything else in S-VI-5 holds.
- **S-VI-6** (amended 02/12/2026).
  - The status bar is one line of segments, in the interface font at 11px with tabular figures.
  - The segment order is unchanged.
  - The needs-you block is a solid pill, 20px tall.
- **S-VI-7** (amended 02/12/2026).
  - The terminal follows the theme: dark in the dark theme, light in the light theme.
  - Its palettes are in the M20 plan: Appendix A (dark) and Appendix G (light).
  - The `file:line` links are unchanged.
- **S-VI-10** (amended 02/12/2026). The header's meta uses the interface font with tabular figures.
- **S-VI-11** (amended 02/12/2026).
  - The selected pane has the cyan ring and no "›".
  - The other panes show one dim "Trả lời…" line that becomes the input on focus.
- **S-VI-17** (amended 02/12/2026). The bundled app font is Inter, which replaces Geist.
- **S-VI-19 The Mac look** (approved for now by the user on 02/12/2026; reference `docs/design/identity/mac/`).
  - **Surfaces:** solid. No glass and no transparency, except the user's background image.
  - **Sidebar:** runs the full height of the window, with the logo and "Termplex" at its top. The title bar and the
    status bar start at its edge.
  - **Chrome and sheet:** the sidebar, the title bar and the status bar share the chrome colour. The main column is a
    sheet with a 12px top-left corner and a 1px line.
  - **Session tabs:** 28px pills. The selected tab is raised (a fill and a 1px shadow), with no underline.
  - **Controls:**
    - rows are 28px with an 8px radius;
    - fields are filled;
    - cards have a 12px radius;
    - the composer is a soft rounded frame with a shadow;
    - a chip that opens a menu is a pop-up button with an up/down chevron;
    - the stop button is round.
  - **Details pane:** switches its tabs with a centred segmented control.
- **S-CH-2** (amended again 02/12/2026). The user's message is a bubble on the right, at most 78 % wide. It replaces
  M20's prompt block.
- **S-SH-1** (amended 02/12/2026). The logo moves from the title bar to the top of the sidebar. The rest of the title
  bar stays as M20-T28 left it.

## Appendix G — Mac tokens (T29; the terminal lines are T32's)

Values come from demo 3, `.stage.mac.dark` / `.light` with the `.t3` text colours. When a token is not listed here,
its current value stays. The same applies to the state colours, `--primary`, `--link`, `--ring`, `--selection-mark`,
the `--need-*` tokens, the diff tokens, the shadows of menus and dialogs, `--overlay` and the window-close tokens.

| Token | Dark | Light |
|---|---|---|
| `--background` (the sheet) | `#1d1e21` | `#ffffff` |
| `--chrome`, `--sidebar` | `#2a2b2f` | `#e8e8eb` |
| `--card` | `#242528` | `#f7f7f8` |
| `--popover`, `--dialog-surface` | `#2a2b2f` | `#ffffff` |
| `--code-surface` | `#26272b` | `#f5f5f7` |
| `--foreground` (and the `*-foreground` that follow it) | `#dcdcdf` | `#242427` |
| `--muted-foreground` | `#a1a3a9` | `#55575e` |
| `--meta-foreground` | `#9597a0` | `#66686f` |
| `--border` (and the borders that follow it) | `#303236` | `#e4e4e7` |
| `--panel-line` (new) | `#36383d` | `#d6d6db` |
| `--input` | `#3d3f45` | `#cfd0d6` |
| `--fill` (new); `--secondary`, `--muted`, `--accent`, `--hover-fill` take its value | `#36383d` | `#dcdce1` |
| `--sidebar-accent` (row hover) | `rgb(255 255 255 / 0.06)` | `rgb(0 0 0 / 0.05)` |
| `--field` (new; search and filter) | `#35373c` | `#dcdce0` |
| `--field-raised` (new; inputs, text areas) | `#26272b` | `#f4f4f6` |
| `--selection-fill` (new) | `#324e59` | `#c9d7de` |
| `--tab-on` (new) | `#3a3c41` | `#ffffff` |
| `--tab-shadow` (new) | `0 1px 2px rgb(0 0 0 / 0.35)` | `0 1px 2px rgb(0 0 0 / 0.1), 0 0 0 1px #d6d6db` |
| `--segment-on` (new) | `#4a4c52` | `#ffffff` |
| `--chat-user-bg` | `#2e3034` | `#f0f0f2` |
| `--composer-bg` (new) | `#26272b` | `#ffffff` |
| `--composer-shadow` (new) | `0 10px 28px rgb(0 0 0 / 0.35)` | `0 8px 24px rgb(0 0 0 / 0.08), 0 1px 2px rgb(0 0 0 / 0.06)` |
| `--kbd-bg` / `--kbd-border` | `#35373c` / `#45474d` | `#f0f0f2` / `#cfd0d6` |
| `--terminal-bg` / `--terminal-fg` (T32) | `#111113` / `#d9d9d9` | `#ffffff` / `#1d1d1f` |
| `--terminal-selection` (T32) | `rgb(76 201 240 / 0.25)` | `rgb(8 108 143 / 0.18)` |

These two are the same in both themes: `--radius-bubble: 18px` and `--font-data: var(--font-sans)`.

**Light terminal palette (T32, `theme.ts`).** It is based on Terminal.app's, with the four colours that demo 3 darkened
for a white background. The 4.5:1 floor of S-VI-16 still lifts any pair that falls short.

| Slot | Normal | Bright |
|---|---|---|
| black | `#1d1d1f` | `#818383` |
| red | `#c23621` | `#d9452f` |
| green | `#1f9a1e` | `#23a822` |
| yellow | `#8f8f1f` | `#a3a31f` |
| blue | `#492ee1` | `#5833ff` |
| magenta | `#b02fb0` | `#c43ac4` |
| cyan | `#2a96a1` | `#1f9fab` |
| white | `#8a8d94` | `#55575e` |
