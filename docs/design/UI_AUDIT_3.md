# UI audit 3: accessibility, large data, motion (18/11/2026)

This audit checks three things, each by measurement:

- **Accessibility:** WCAG 2.2 AA contrast, the keyboard, accessible names and live regions.
- **Large data:** the app with 500 sessions, a 5 000-message transcript and a 25 000-file tree.
- **Motion:** contract rule C9 (`DESIGN_SYSTEM.md` §0.1) and `prefers-reduced-motion`.

Main is at `b47a19d`. Findings are ranked by user impact, and each says which package fixes it. The large-data numbers sit next to the Rust lead's `docs/reviews/PERF.md`, which measured the real app on the same data set (branch `rust/e2e-perf`).

## Method

- **Build and data:**
  - The production build is served by `vite preview`, with the browser-preview fake.
  - `?scenario=huge` (new, `ui/src/ipc/preview.ts`) loads the PERF.md data set:
    - 500 sessions in one project;
    - one session, `perf-5k`, holding 5 000 alternating messages of about 230 characters;
    - 25 000 files: `src/m000…m199` × 100, and `flat/` × 5 000.
- **Browser:** Edge, headless, at 1440×900 (960×600 for the shots). Other agents' builds shared the CPU, so a number moves by about ±30 %. The tables give every run.
- **Contrast:**
  - Every visible text node, input value and placeholder was checked in 33 screen states, in light and in dark. That makes 66 sweeps and about 4 100 samples. The states cover every view, all 18 Settings panes, the dialogs, the menus, the popover, and the empty, error and onboarding scenarios.
  - Colours were resolved through a canvas, and backgrounds were composited up the ancestor chain, including alpha and opacity.
  - Disabled controls are exempt, as WCAG allows.
  - Non-text pairs (focus ring, control edges, status dots) were computed from the resolved tokens.
- **Names:** Chromium's accessibility tree (`Accessibility.getFullAXTree`) was read in the same 66 states. A finding is every pressable or editable role whose name is empty.
- **Keyboard:**
  - Tab was walked through 11 screens until focus wrapped. The walk recorded the order and whether each stop changes visibly when it takes focus. Styles were read after 230 ms, because rows and buttons ease their ring in over 150 ms.
  - Esc was pressed with one layer open, and then with two layers open (a menu over a dialog, a tooltip over a dialog, a listbox over Settings).
  - Focus was put in a live terminal.
- **Large data:**
  - Timings run from the action to the frame after the expected content appears, using a `requestAnimationFrame` loop.
  - Long tasks come from a `PerformanceObserver`.
  - Scrolling moved a container a fixed number of pixels per frame for 120 frames.
  - Heap and DOM node counts come from the Chrome DevTools Protocol (`Performance.getMetrics`).
- **Motion:**
  - A PostCSS walk of every stylesheet listed each transition and animation, and each state rule (hover, active, focus, selected, open) that changes more than colour.
  - The flagged rules were then measured in the browser.

## Findings, ranked

### Accessibility

1. **Agent status is never announced** (WCAG 4.1.3).
   - The UI has no live region for session state. An agent can finish a turn, ask for permission or fail, and a screen reader says nothing.
   - The desktop notification does not cover the gap. It is sent only for a permission request or a finished turn, never for a failure (`crates/ac-core/src/notify_rules.rs`). With "suppress when focused" on, the default, it is never sent for the open session while the window has focus.
   - The sidebar dot, the header state and the Split view count are visual only.
   - **Fix (A3-1):**
     - add one polite announcer: a visually hidden live region that is mounted at start;
     - announce any session that starts to need the user ("<title> · <state>": attention or failure);
     - announce every state change of the open session.
2. **A live terminal keeps the keyboard** (WCAG 2.1.2), and its input is named in English.
   - In a terminal, the standard keys all stay in xterm's input: Tab, Shift+Tab, Esc, Ctrl+Tab and F6.
   - Only app shortcuts reach out, such as Ctrl+K for the palette, and Esc on the palette returns focus to the terminal. Nothing tells the user any of this.
   - The input's accessible name is xterm's default, "Terminal input". The screen-reader overflow message is also English.
   - **Fix (A3-1):**
     - Ctrl+Tab and Ctrl+Shift+Tab move focus to the next or previous control outside the terminal (a shell cannot tell Ctrl+Tab from Tab);
     - name the input in the interface language, and say the exit key in the name, as VS Code does;
     - translate xterm's two strings through `Terminal.strings`.
3. **The focus ring is under 3:1 on selected and hovered rows** (WCAG 1.4.11).
   - `--ring` is drawn as a 2 px inset on a row, or a border plus halo on a control.

   | Theme | Ring | On | Ratio |
   |---|---|---|---|
   | light | `#8c8c8c` | `--sidebar-accent` `#eaeaea` (selected or hovered shell row) | 2.80:1 |
   | dark | `#737373` | `--sidebar-accent` `#353535` | 2.59:1 |
   | dark | `#737373` | `--accent` `#404040` (a focused ghost button under the pointer) | 2.19:1 |

   - It passes on every other surface: 3.03–4.18:1.
   - Shot: `audit/before-a3-focus-selected-dark-1440.png`.
   - **Fix (A3-1):** light `--ring: #808080` (3.28:1 on `#eaeaea`, 3.95:1 on white); dark `--ring: #949494` (3.42:1 on `#404040`, 4.04:1 on `#353535`, 6.53:1 on the background). `--ring-halo` follows the ring.
4. **Toasts create their live region together with the message** (WCAG 4.1.3).
   - `Flash` renders `.flash-stack` only while there are messages. Each polite message therefore arrives inside a live region that did not exist a moment before.
   - NVDA and JAWS often skip such insertions. Errors use `role="alert"`, which is announced on insertion, so they are not affected.
   - **Fix (A3-1):** keep the stack mounted while it is empty, as an `aria-live="polite"` container. Errors keep `role="alert"`.
5. **Closing Settings drops focus to the page root** (WCAG 2.4.3).
   - After Esc, X or Back, focus lands on the root, and the next Tab starts again in the title bar.
   - Dialogs, menus and the palette return focus to their opener; Settings is the one full-window view that does not.
   - **Fix (A3-1):** return focus to the control that opened Settings. If that control is gone, use the sidebar's Cài đặt button.
6. **The attention dot is 2.96:1 on a selected row** (WCAG 1.4.11). Light `--agent-question` `#ea580c` sits on `#eaeaea` when you open the session that is waiting for you. **Fix (A3-1):** `#d9510b` (3.40:1 on `#eaeaea`, 4.09:1 on white).

### Large data (`?scenario=huge`)

| Step | Runs (ms) | Longest task (ms) | DOM nodes | Budget (PERF.md) |
|---|---|---|---|---|
| Load → sidebar with data | 428, 448 | 100 | 249 | ≤ 1 000 |
| Open Project A | 13, 14 | 0 | | ≤ 100 |
| "Hiện thêm 482 phiên" → 493 rows | 118, 89, 67, 42, 41, 40 | 58 | 4 187 | ≤ 100 |
| Sidebar scroll (493 rows) | median 16.7, p95 17.1, max 17.9 | 0 | | median ≤ 17 |
| **Open `perf-5k` (5 000 messages)** | **1 628, 1 487, 1 001, 868, 813, 956** | **1 394** | **24 272** | ≤ 300 |
| Transcript scroll (400 032 px) | median 16.7, p95 32.8, max 130 | 0 | | median ≤ 17 |
| **Open Details with that transcript open** | **712, 416, 458, 315, 369** | **683** | | ≤ 300 |
| Files tab → root | 38 | 0 | | ≤ 100 |
| Open `src` (200 folders) | 61 | 0 | | ≤ 300 |
| **Open `flat` (5 000 files)** | **708, 459, 435** | **388** | **66 214** | ≤ 300 |
| — with `content-visibility: auto` on rows | 328, 323 | 164 | 66 214 | |
| Tree scroll (5 202 rows) | p95 37.3 / 26.0 / 21.9; up to 17 of 120 frames over 33 | 50 | | median ≤ 17 |
| **"Xem song song" → 498 panes** | **289, 219, 181, 143, 176** (real app: 630–767) | **140** | 9 198 | ≤ 300 |
| Heap: start / everything open / after GC | 8.0 / 66.1 / 19.8 MB | | | |

7. **A 5 000-entry folder renders every row.**
   - It takes 435–708 ms, with a 388 ms long task, and builds 66 214 DOM nodes (12.7 per row: the row, its tooltip wrapper, two icons and the name).
   - Scrolling then drops up to 17 frames in 120.
   - `content-visibility` saves about 120 ms but still misses the budget and keeps every node.
   - PERF.md measured 577–736 ms in the real app.
   - **Fix (A3-2):**
     - render a folder's first 500 entries, then one "Hiện thêm N tệp" row that adds 500 more;
     - this is the pattern of the sidebar's "Hiện thêm N phiên" and the transcript's "Hiện N tin cũ hơn";
     - the row is a tree item, so arrow keys reach it and Enter runs it;
     - the filter box still finds any file.
8. **"Xem song song" builds a pane for every session that is not done.**
   - With 500 sessions it builds 498 panes and sends one `sessionPeek` per pane. Each answer sets state on its own, so the view renders once per pane.
   - The preview fake answers in the same tick and renders in 143–289 ms. The real app answers over IPC and takes 630–767 ms (PERF.md).
   - **Fix (A3-2):**
     - show the first 24 panes (the existing order puts "needs you" first), then "Hiện thêm {n} phiên", which adds 24;
     - peek only the shown panes.
9. **A 5 000-message transcript renders every block.** It opens in 813–1 628 ms and has 24 272 nodes. Opening the Details pane with it on screen re-lays out all 5 000 blocks (315–712 ms). **Owned by the Rust lead:** `rust/e2e-perf` `f96a955` renders the newest 200 blocks with "Hiện {n} tin cũ hơn", and PERF.md measured 140 ms. That branch is not on main yet. UI re-measures both rows after it lands and does not touch `Transcript.tsx`.
10. **No windowing.**
    - With findings 7–9 fixed, every view renders at most a few hundred rows. That is within budget, and the sidebar list already scrolls at 16.7 ms per frame with 493 rows.
    - A windowed tree or transcript would also need extra work:
      - keeping the roving tab stop and the focused row mounted;
      - `aria-setsize` and `aria-posinset` for screen readers;
      - variable heights for messages.
    - Revisit if one folder or one session ever needs tens of thousands of rows rendered at once.

### Motion (C9)

11. **The Settings search highlight disappears under reduced motion.** The jump target's highlight exists only as a 3 s background animation. The reduced-motion rule turns animations off, so the target gets no highlight at all. **Fix (A3-1):** under `prefers-reduced-motion`, a static `--accent` fill. The class is already removed after 3 s.
12. **The reduced-motion switch misses pseudo-elements.** `* { animation: none; transition: none }` does not match `::before` and `::after`. Nothing animates there today, so this is latent. **Fix (A3-1):** `*, ::before, ::after`.

## Checked and kept

- **Text contrast passes everywhere.** The 66 sweeps found 0 failures. The tightest pairs:

  | Ratio | Pair |
  |---|---|
  | 4.56:1 | muted text on the selected shell row |
  | 4.57:1 | dark title-bar search placeholder on its fill |
  | 4.58:1 | diff line numbers on the deletion tint |
  | 4.61:1 | palette subtitles on the hovered row |

- **Names:** 0 unnamed controls in the 66 accessibility-tree reads. `a11y.test.tsx` already enforces this in jsdom.
- **Tab order and focus:**
  - Every tabbable element on the 11 screens is reached in reading order, and focus wraps.
  - Dialogs keep focus inside.
  - Every stop changes visibly. The composer shows its ring on the box (`:focus-within`), not on the textarea.
- **Esc:**
  - Palette, menus, the usage popover, the delete dialog and tooltips close the top layer and return focus to their trigger.
  - Settings clears its search before it closes.
  - **Kept by spec:** with a tooltip showing on a focused trigger, Esc closes the owning dialog or Settings in one press. S-SE-2 and its W0 test fix this for Settings, and dialogs follow it. Orca (Radix) closes the tooltip first, which costs keyboard users a second press.
- **Target size (WCAG 2.5.8):** no pointer target under 24×24 px has another target within its 24 px circle.
- **Input and border edges** are 1.26:1 in light and 1.47–1.57:1 in dark. `DESIGN_SYSTEM.md` §2 lists them under "known limits, accepted" (Orca values). A field is identified by its label and fill, and controls whose only shape is an edge use `--control-border` (3.03–4.18:1).
- **The warning dot and bar** (`--status-warning` `#ca8a04`, 2.69–2.94:1 in light) always sit next to the percentage they mark.
- **C9:**
  - The 19 transitions animate only colour, background, border colour, box-shadow and opacity, plus `transform` for chevron rotation and the switch thumb.
  - The 11 animations are spinners, 200 ms enter fades, the modal and palette 95 → 100 % zoom (Orca), and the toast's 8 px rise.
  - Nothing animates layout.
  - The modal's script-driven exit already checks `prefers-reduced-motion`.
  - Two state rules change more than colour:
    - selected rows use weight 600, which is in the `DESIGN_SYSTEM.md` state table (Orca);
    - a session card shows its branch on hover inside its fixed 28 px box (measured: no height change on any of 8 cards).

## Packages

| Package | Owner | Findings | Files |
|---|---|---|---|
| A3-1 `ui/audit-3` | UI lead | 1–6, 11, 12, the `huge` scenario, tests | `styles/tokens.css`, `styles/base.css`, `ui/flash.tsx`, a new `ui/announce.ts`, `state/sessions.ts`, `app/App.tsx`, `features/settings/SettingsPage.tsx`, `features/settings/settings.css`, `features/terminal/TerminalView.tsx`, `i18n/{vi,en}.ts`, `a11y.test.tsx`, `DESIGN_SYSTEM.md` ring values |
| A3-2 `ui/audit-3-b` | Codex, reviewed by the lead | 7, 8 | `features/files/{tree.ts,FileTree.tsx,FilesView.tsx,files.css}`, `features/grid/{SplitView.tsx,grid.css}` and their tests |
| Rust `rust/e2e-perf` | Rust lead | 9 | `features/chat/Transcript.tsx`, `chat.css` |

`a11y.test.tsx` gains three guards:

- a contrast table computed from `tokens.css`, both themes, text 4.5:1 and non-text 3:1, for the pairs above;
- the announcer;
- the persistent toast region.
