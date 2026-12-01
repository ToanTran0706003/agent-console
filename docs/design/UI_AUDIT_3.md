# UI audit 3: accessibility, large data, motion (18/11/2026)

This audit checks three things, each by measurement:

- **Accessibility:** WCAG 2.2 AA contrast, the keyboard, accessible names and live regions.
- **Large data:** the app with 500 sessions, a 5 000-message transcript and a 25 000-file tree.
- **Motion:** contract rule C9 (`DESIGN_SYSTEM.md` §0.1) and `prefers-reduced-motion`.

Main was at `b47a19d` for the audit. Findings are ranked by user impact, and each says which package fixes it. The large-data numbers sit next to the Rust lead's `docs/reviews/PERF.md`, which measured the real app on the same data set (branch `rust/e2e-perf`).

The fixes are on `ui/audit-3`. The "after" numbers in [Result](#result) come from its production build at `340155a`, with main `fc25188` merged in, which carries `rust/e2e-perf`. The shots also carry the dark `--link` change (finding 14).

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
  - **Token pairs:** every text token on 17 surfaces, every foreground on its own fill, and every mark on 9 surfaces, in both themes: 244 pairs per theme. The surfaces include the selected, hovered, pressed and menu-focus fills and the diff, success and error tints. A see-through surface is composited on `--card`, and `color-mix` is premultiplied, as browsers do (the same resolver as `a11y.test.tsx`). Each pair under its minimum was then looked up in the stylesheets, to see whether the UI ever draws it.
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

The numbers are IDs, and code comments cite them. Findings 13 and 14 came out of the token pairs while fixing; they are listed at their rank.

### Accessibility

1. **Agent status is never announced** (WCAG 4.1.3).
   - The UI has no live region for session state. An agent can finish a turn, ask for permission or fail, and a screen reader says nothing.
   - The desktop notification does not cover the gap. It is sent only for a permission request or a finished turn, never for a failure (`crates/ac-core/src/notify_rules.rs`). With "suppress when focused" on, the default, it is never sent for the open session while the window has focus.
   - The sidebar dot, the header state and the Split view count are visual only.
   - **Fix (A3-1):**
     - add one polite announcer: a visually hidden live region that is mounted at start;
     - announce any session that starts to need the user ("<title>: <state>": attention or failure);
     - announce every state change of the open session;
     - say nothing while the sessions load.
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
13. **Error text is under 4.5:1 on rows and tints** (WCAG 1.4.3).
   - Error text was drawn in `--destructive`, a mark colour. It reaches 4.5:1 only on white and on the dark card.
   - Light: 4.05:1 on a selected shell row; 4.47:1 on hovered rows, `--muted`, `--sidebar` and `--accent`; 3.79:1 on its own 14 % tint. The terminal's exit bar was a 10 % tint that let the dark terminal show through: 3.59:1.
   - Dark: 3.61:1 on `--accent`, 4.27:1 on a selected shell row.
   - It is drawn by 28 rules in 15 stylesheets: error lines, failed states, the D of a deleted file, confirm bars.
   - **Fix (A3-1):**
     - a text token, `--destructive-text`: light `#c10007` (6.42:1 on card, 5.34:1 on a selected shell row, 4.99:1 on its 14 % tint), dark `#ffa2a2` (9.34 / 6.39 / 7.72);
     - all 28 rules use it; icons and fills keep `--destructive`, which meets 3:1 everywhere (3.61:1 and up);
     - the exit bar is opaque.
     - A test fails the build when a rule draws text in `--destructive`.
4. **Toasts create their live region together with the message** (WCAG 4.1.3).
   - `Flash` renders `.flash-stack` only while there are messages. Each polite message therefore arrives inside a live region that did not exist a moment before.
   - NVDA and JAWS often skip such insertions. Errors use `role="alert"`, which is announced on insertion, so they are not affected.
   - **Fix (A3-1):** keep the stack mounted while it is empty, as an `aria-live="polite"` container. Errors keep `role="alert"`.
5. **Closing Settings drops focus to the page root** (WCAG 2.4.3).
   - After Esc, X or Back, focus lands on the root, and the next Tab starts again in the title bar.
   - Dialogs, menus and the palette return focus to their opener; Settings is the one full-window view that does not.
   - **Fix (A3-1):** give focus to the sidebar's Cài đặt entry. Whatever opened Settings (that entry, the palette, a shortcut) went with the shell, so there is no opener to return to.
6. **The attention dot is 2.96:1 on a selected row** (WCAG 1.4.11). Light `--agent-question` `#ea580c` sits on `#eaeaea` when you open the session that is waiting for you. **Fix (A3-1):** `#d9510b` (3.40:1 on `#eaeaea`, 4.09:1 on white).
14. **A link colour is 3.34:1 on a selected row in dark** (WCAG 1.4.3).
   - `--link` `#4493f8` on `--accent` `#404040` is the R of a renamed file on the selected row of Changes and of Files (3.81:1 while the row is pressed).
   - **Fix (A3-1):** dark `--link: #6cb6ff`, which gives 4.83:1 on a selected row and 8.34:1 on card. Light `#0969da` is 4.76:1 there and stays.

### Large data (`?scenario=huge`)

| Step | Runs (ms) | Longest task (ms) | DOM nodes | Budget (PERF.md) |
|---|---|---|---|---|
| Load → sidebar with data | 428, 448, 249, 220 | 100 | 249 | ≤ 1 000 |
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
     - the row is a tree item, so arrow keys reach it and Enter runs it; focus then moves to the first new row;
     - the filter box still finds any file.
8. **"Xem song song" builds a pane for every session that is not done.**
   - With 500 sessions it builds 498 panes and sends one `sessionPeek` per pane. Each answer sets state on its own, so the view renders once per pane.
   - The preview fake answers in the same tick and renders in 143–289 ms. The real app answers over IPC and takes 630–767 ms (PERF.md).
   - **Fix (A3-2):**
     - show the first 24 panes (the existing order puts "needs you" first), then "Hiện thêm {n} phiên", which adds 24 and moves focus to the first new pane;
     - peek only the shown panes.
9. **A 5 000-message transcript renders every block.** It opens in 813–1 628 ms and has 24 272 nodes. Opening the Details pane with it on screen re-lays out all 5 000 blocks (315–712 ms). **Owned by the Rust lead:** `rust/e2e-perf` `f96a955` renders the newest 200 blocks with "Hiện {n} tin cũ hơn", and PERF.md measured 140 ms. UI re-measured both rows after it reached main (see [Result](#result)) and did not touch `Transcript.tsx`.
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

## Every token pair

| | Light | Dark |
|---|---|---|
| Pairs under their minimum on main | 54 of 227 | 19 of 227 |
| Pairs under their minimum on the branch | 52 of 244 | 11 of 244 |
| … of these, drawn by the UI | 0 | 0 |

The branch adds 17 pairs per theme: `--destructive-text` on each surface. Every pair that was drawn under its minimum on main is fixed: the ring (finding 3), the attention dot (6), error text (13) and the link (14).

These pairs stay under their minimum, and the UI does not draw them:

| Pair | Light | Dark | Why it stays |
|---|---|---|---|
| `--destructive` as text, on 13 surfaces (light) or 4 (dark) | 3.79–4.48 | 3.61–4.27 | No rule draws text in it, and a test enforces this. It stays the colour of icons and fills, where 3:1 applies. |
| `--status-warning` (dot, bar), on 9 surfaces | 2.44–2.94 | passes | Accepted in `DESIGN_SYSTEM.md` §2: it always sits next to the percentage it marks. |
| Coloured text on `--active-fill` | 4.11–4.38 | passes | Only while a row of Changes or Files is pressed: its M, C and R letters are 4.33–4.38:1. `.btn-destructive:active` is the same case (3.96–4.17). `--agent-working` text never sits there. |
| Coloured text on `--sidebar-accent` | 4.09–4.36 | passes | Not drawn. Shell rows show state as a dot, and the Settings nav and search results have no coloured text. |
| Coloured text on `--focus-fill-menu` | 4.07–4.38 | passes | Not drawn. Menu items use the foreground. The danger item has its own colour: light 7.25 (rest) / 6.07 (focus), dark 6.24 / 4.66. |
| Coloured and muted text on the diff, success and error tints | 3.83–4.50 | passes | Not drawn. Diff lines use the foreground, with muted line numbers (4.58 measured). Badges use their own pair. Error banners hold only `--destructive-text` and buttons. |
| `--control-border` on selected or hovered rows | 2.80 | 2.19–2.97 | Checkboxes sit in dialogs and switches on Settings cards. The exception is the 3 s highlight of a Settings search target, which puts a switch on `--accent` (2.19:1 in dark). The highlight itself is the cue. |
| `--split-divider`, on 1 surface (light) or 4 (dark) | 3.00 | 2.15–2.97 | No rule uses the token. |

`a11y.test.tsx` computes every drawn pair from `tokens.css`, in both themes. A token change that takes a drawn pair under its minimum fails the build.

## Checked and kept

- **Rendered text contrast passes everywhere.** The 66 sweeps found 0 failures. The tightest pairs:

  | Ratio | Pair |
  |---|---|
  | 4.56:1 | muted text on the selected shell row |
  | 4.57:1 | dark title-bar search placeholder on its fill |
  | 4.58:1 | diff line numbers on the deletion tint |
  | 4.61:1 | palette subtitles on the hovered row |

  The sweeps did not catch findings 13 and 14. Those need error text or a renamed file on a hovered or selected row, or a failed terminal, and none of the 33 states shows one. The token pairs did.
- **Names:** 0 unnamed controls in the 66 accessibility-tree reads. `a11y.test.tsx` already enforces this in jsdom.
- **Tab order and focus:**
  - Every tabbable element on the 11 screens is reached in reading order, and focus wraps.
  - Dialogs keep focus inside.
  - Every stop changes visibly. The composer shows its ring on the box (`:focus-within`), not on the textarea.
- **Esc:**
  - Palette, menus, the usage popover, the delete dialog and tooltips close the top layer and return focus to their trigger.
  - Settings clears its search before it closes.
  - **Kept by spec:** with a tooltip showing on a focused trigger, Esc closes the owning dialog or Settings in one press. S-SE-2 and its W0 test fix this for Settings, and dialogs follow it. The reference app (Radix) closes the tooltip first, which costs keyboard users a second press.
- **Target size (WCAG 2.5.8):** no pointer target under 24×24 px has another target within its 24 px circle.
- **Input and border edges** are 1.26:1 in light and 1.47–1.57:1 in dark. `DESIGN_SYSTEM.md` §2 lists them under "known limits, accepted" (reference-app values). A field is identified by its label and fill, and controls whose only shape is an edge use `--control-border` (3.03–4.18:1).
- **The warning dot and bar** (`--status-warning` `#ca8a04`, 2.44–2.94:1 in light) always sit next to the percentage they mark.
- **C9:**
  - The 19 transitions animate only colour, background, border colour, box-shadow and opacity, plus `transform` for chevron rotation and the switch thumb.
  - The 11 animations are spinners, 200 ms enter fades, the modal and palette 95 → 100 % zoom (the reference app), and the toast's 8 px rise.
  - Nothing animates layout.
  - The modal's script-driven exit already checks `prefers-reduced-motion`.
  - Two state rules change more than colour:
    - selected rows use weight 600, which is in the `DESIGN_SYSTEM.md` state table (the reference app);
    - a session card shows its branch on hover inside its fixed 28 px box (measured: no height change on any of 8 cards).

## Result

Measured on the branch's production build, with the same scripts, browser and data as above.

### Accessibility

| Check | Main `b47a19d` | Branch |
|---|---|---|
| Rendered text under 4.5:1 (66 sweeps) | 0 of about 4 100 | 0 of 4 164 |
| Token pairs drawn under their minimum | ring on 3 surfaces, attention dot, error text, link | 0 |
| Unnamed controls (66 accessibility-tree reads) | 0 | 0 |
| Tab walks (11 screens): every stop reached in order, focus wraps, visible change | yes (composer: on its box) | yes (composer: on its box) |
| Focus after Esc in Settings, or after Esc on its search and then Esc again | page root | the sidebar's Cài đặt entry |
| Keyboard way out of a live terminal | none | Ctrl+Tab, Ctrl+Shift+Tab (Tab, Shift+Tab and Esc stay in the shell; Ctrl+K still opens the palette) |
| Terminal input name | "Terminal input" | "Terminal. Nhấn Ctrl+Tab để rời khỏi terminal." |
| Session state for screen readers | nothing | a polite region: "<title>: <state>" |
| Toast region exists before the first toast | no | yes |

### Large data

| Step | Main | Branch (3 runs) |
|---|---|---|
| Load → sidebar with data | 220–448 ms | 253–334 ms (no change of ours; the CPU was shared less) |
| "Hiện thêm 482 phiên" → 493 rows | 40–118 ms | 45–49 ms |
| Open `perf-5k` | 813–1 628 ms, longest task 1 394 ms, 24 272 nodes | 106–112 ms (newest 200 blocks), longest task 95–100 ms, 5 075 nodes |
| Transcript scroll | p95 32.8 ms, max 130 ms | p95 16.8–16.9 ms, max 82–85 ms (1 frame in 120 over 33 ms) |
| Open Details with that transcript open | 315–712 ms | 33–36 ms |
| Open `flat` (5 000 files) | 435–708 ms, longest task 388 ms, 5 202 rows, 66 214 nodes, 57 MB heap | 49–67 ms, no long task, 703 rows, 11 019 nodes, 23 MB |
| Tree scroll | p95 21.9–37.3 ms, up to 17 frames over 33 ms | p95 16.8 ms, 0 frames over 33 ms |
| "Hiện thêm 500 tệp" | n/a | 65–85 ms, longest task 50–68 ms (1 203 rows, 15 020 nodes) |
| "Xem song song" | 143–289 ms, longest task 140 ms, 498 panes, 9 198 nodes, 66 MB heap | 48–57 ms, no long task, 24 panes, 4 461 nodes, 28 MB |
| "Hiện thêm 24 phiên" | n/a | 23–29 ms (48 panes) |
| Grid scroll | p95 20 ms | p95 16.8–16.9 ms, 0 frames over 33 ms |
| Heap at the end, after GC | 19.8 MB | 17.3 MB |

Every step is within its PERF.md budget. Opening `perf-5k` still has one long task of about 100 ms, while 200 blocks render.

Shots, 1440 and 960, light and dark:

- `audit/{before,after}-a3-files-5k-*.png`: the `flat` folder;
- `audit/{before,after}-a3-grid-500-*.png`: the Split view at its end;
- `audit/{before,after}-a3-focus-selected-*-1440.png`: the ring on the selected row.

### Found in review

- A3-2's "Hiện thêm 24 phiên" sat over the last row of panes. The button's top was at 804 px, and the pane under it ended at 876 px: the grid shrank to the height of its scroller. With `.gridv { flex: 1 0 auto; }`, the grid keeps its rows' height, and the button sits after them (pane ends at 812 px, button at 828 px).
- Codex put its new CSS rules at the top of the stylesheets. They now sit next to the rules they belong with.

### Open

- **The last "Hiện {n} tin cũ hơn" press drops focus.** In `Transcript.tsx`, the button unmounts once every block is shown, and focus falls to the page root. Files and the Split view move focus to the first new row or pane, but a message cannot take focus. The fix needs a focus target, such as the list or the oldest message. This is the Rust lead's paging code.

## Packages

| Package | Owner | Findings | Files |
|---|---|---|---|
| A3-1 `ui/audit-3` | UI lead | 1–6, 11–14, the `huge` scenario | `styles/{tokens,base}.css`, `ui/flash.tsx`, `ui/announce.tsx` (new), `ui/Modal.tsx` (exports `FOCUSABLE`), `app/App.tsx`, `features/settings/{SettingsPage.tsx,settings.css}`, `features/terminal/{TerminalView.tsx,terminal.css}`, `i18n/{vi,en}.ts`, `ipc/preview.ts`, and the 15 stylesheets that draw error text; docs: `DESIGN_SYSTEM.md`, `docs/product/{SPEC,TRACEABILITY}.md` (S-GL-8, S-GL-9 new; S-GL-6, S-SE-2, S-DT-4, S-SV-1 extended) |
| A3-2 `ui/audit-3-b` | Codex, reviewed by the lead | 7, 8 | `features/files/{tree.ts,FileTree.tsx,FilesView.tsx,files.css}`, `features/grid/{SplitView.tsx,layout.ts,grid.css}` and their tests |
| Rust `rust/e2e-perf` | Rust lead | 9 | `features/chat/Transcript.tsx`, `chat.css` |

The tests that fail on a regression:

- `a11y.test.tsx`:
  - every drawn token pair, computed from `tokens.css` in both themes (text 4.5:1, ring and marks 3:1);
  - no rule draws text in `--destructive`;
  - the reduced-motion rule covers `::before` and `::after`, and the Settings search target keeps a still highlight;
  - the announcer: a session that starts to need you, every state change of the open session, and nothing said while the sessions load;
  - toasts: their region exists before the first toast, and an error is an alert;
  - Settings gives focus to its sidebar entry.
- `TerminalView.test.tsx`: Ctrl+Tab and Ctrl+Shift+Tab leave the terminal, and its input is named in the interface language.
- `tree.test.ts`, `FilesView.test.tsx`, `SplitView.test.tsx`: the 500-entry and 24-pane caps, their "more" controls, and where focus goes.
