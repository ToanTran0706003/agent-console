# UI audit 4: Vietnamese users on Windows (18/11/2026)

This round starts with four problems from the review of UI_AUDIT_3 (package A4-0). The audit itself covers five checks, each by measurement:

1. IME: Enter while composing never sends or submits.
2. Vietnamese marks are not clipped.
3. Display scaling at 125, 150 and 175 %.
4. Windows high contrast (forced colours) and reduced motion.
5. vi-VN numbers, dates and plurals.

Main was at `da6cdf4`.

## A4-0: from the UI_AUDIT_3 review

Measured on the production build with `?scenario=huge` (498 live sessions) and on the seed (8 live sessions), in Edge at 1440×900 and 960×600, light and dark. The numbers are the same in both themes.

| | Main `da6cdf4` | A4-0 |
|---|---|---|
| Split view titles cut, of 24 (huge), at 1440 / 960 | 22 / 24; a title gets 62 px at 1440 and 8 px at 960 (one letter) | 0 / 0 |
| Pane heights (huge) | 172 px each | 102 px for the 18 quiet panes, 150 and 184 px for the others |
| Grid height (huge, 24 panes) | 940 px: it scrolls at 1440 | 720 px: it fits, with "Hiện thêm 24 phiên" in view |
| Pane heights (seed, 1440) | 245 px each: the rows stretched to fill the view | 150, 156 and 184 px: as tall as what they hold |
| Sidebar header count "498" | cut to "4…" in a 16 px box | whole, in a 4-digit box (32 px) |
| Focus after the last "Hiện {n} tin cũ hơn" (perf-5k, 24 presses by keyboard) | the page (`body`), no ring | the transcript, with the ring |

1. **The state took the title's width** (C1). The state sat in a 104 px box on the title's line, so a 217 px pane left 62 px for the title, and a 960 px window left 8 px. Every "Phiên số…" read the same.
   - **Fix:** the title has the whole first line; the state (dot and label) has the line under it.
   - The ghost title button reaches into the pane's padding. Its text now lines up with the state, the preview and the reply box, on one left edge (C4).
2. **The host count in the sidebar header was cut** (C1). "498" sat in a 16 px box and read "4…".
   - **Fix:** the count's box is 4 digits wide (`4ch`, tabular numbers), and it stays when the count is 0. The same box is used in the hosts list.
3. **Sleeping panes were as tall as working ones.** A session asleep with nothing unread has nothing to read or answer, yet it took a 172 px pane. On the seed, few panes stretched their rows to fill the view: 245 px each, mostly empty.
   - **Decision:** a session asleep with nothing unread gets a compact pane: its title, its state and the reply box (102 px). Every other pane is at least 150 px tall, and a row is as tall as its panes. The order already puts the quiet panes last, so they fill whole rows.
   - In a row shared with a full pane, a quiet pane takes the row's height, and its reply box sits at the foot, in line with the others.
   - A sleeping session whose last turn the user has not seen keeps its full pane.
   - This is the IDEAS note "cards size to their content", without the packing.
4. **The last "Hiện {n} tin cũ hơn" dropped the focus** (WCAG 2.4.3). The button goes away with its last page, and the focus fell to the page. "Tới mới nhất" did the same.
   - **Fix:** the transcript list takes the focus (`tabIndex=-1`, without scrolling). A keyboard user sees the ring around it. From there, the arrows and Page Up/Down scroll it, and Tab goes on to the composer.

SPEC: S-SV-1, S-SV-3, S-SB-2 and S-CH-3 say this now.

Tests:

- `GridPane.quiet.test.tsx`: the compact pane, and the full pane of a sleeping session with an unseen turn.
- `Transcript.focus.test.tsx`: the focus after the last page, and after "Tới mới nhất".
- `spec.test.tsx`:
  - S-SV-1: a pane is at least 150 px and a quiet pane is compact, with no stretched rows.
  - S-SV-3: the head is two lines.
  - S-SB-2: the count is 4 digits wide.

Shots:

- `audit/{before,after}-a4-grid-top-*.png`: huge, light and dark, 1440 and 960;
- `audit/{before,after}-a4-grid-few-*.png`: the seed;
- `audit/{before,after}-a4-transcript-focus-dark-1440.png`.

## The audit: A4-1, A4-2, A4-3

Measured in Edge on production builds of main (`f9871cf`, with the branch's preview scenario) and of the branch. `?scenario=accents` (new) puts the tallest Vietnamese letters, a capital with two marks above (Ẫ Ỡ Ữ) and a dot below (Ặ Ộ Ự), in every project, title, note, branch, message, code block and file name; `&lang=en` opens the preview in English. Scaling is Edge's device scale factor; high contrast is Edge's forced-colours emulation of the Windows themes, light and dark, over 11 screens.

| Check | Main | Branch |
|---|---|---|
| 1. IME (A4-1) | 14 of 21 Enter/Esc handlers sent, submitted or closed on a key the IME owned (`ime.test.tsx`) | 0: one `composing()` rule (S-GL-10) |
| 2. Marks cut (A4-3), 100 % | 161 cut texts of 11 kinds; branch labels lost 3 device px of their marks (68 of them), titles 1-2 px | 0 px cut |
| 2. Chat at 20 px (A4-3) | 58: lines 22 px apart, so a capital's marks met the dot below in the line above | 0: chat lines are the size plus a constant (22 px at 14) |
| 2. Fields (A4-3) | 3 of 6 fields cut 1-2 px off the marks (create dialog, Settings, Split view reply) | 0, same 36 and 28 px boxes, same baseline |
| 3. Scaling 125 / 150 / 175 % | marks as at 100 %; menu separators drawn 1 or 2 px unevenly at 125 and 150 %; no blurred text, icons on whole pixels | marks 0 px cut at each scale; separators even |
| 4. High contrast (22 screens) | 98 of 188 status marks vanished; 216 of 714 focus stops showed no ring; switches showed no state; 8 selected items looked like the others | 0; 0; a switch shows its state; 0 (the Settings breadcrumb is left as text on purpose) |
| 4. Reduced motion | already still since UI_AUDIT_3: 0 animations | unchanged |
| 5. Numbers (A4-2), 20 Settings panes plus tooltips | vi 6 findings (decimal points, "$" before an amount, ungrouped digits), en 6 | 0 and 0 (one hit left is a CLI version, "157.0") |

A4-3, what changed:

- **A line that ends in an ellipsis clips sideways only** (57 rules): `overflow-x: clip` with `min-width: 0` instead of `overflow: hidden`, so the marks above and the dot below may leave the box. A clamp of several lines must clip, so its box grows 3 px up (`margin-top: -3px; padding-top: 3px`).
- **Fields are sized by their line and padding**, not a fixed height: the box was the font's ascent, under the marks.
- **Chat lines grow with the chat size** (`calc(var(--chat-size) + 8px)`, 22 px at the default); `scale.test.ts` accepts such a line when its default is on the scale.
- **High contrast**: an outline ring on every focus stop; status dots, usage bars, project colours and swatches keep their colour; a switch shows its state; a selected, current or pressed item takes the system's selection colours; menu separators and the project tile edge are borders, which the system keeps (a 1 px fill or a shadow ring vanished).
- "Tới mới nhất" is centred by auto margins instead of a translate (no measured change; it removes a transformed layer from a text label).

SPEC: S-GL-11 (new), S-GL-1 (short dates). Tests: `windows.test.ts` (6, reads every stylesheet so a rule that brings a problem back fails with its file and selector), `scale.test.ts`, `Sidebar.a2b.test.tsx`, `P3Shell.test.tsx`.

Shots:

- `audit/{before,after}-a4-3-{shell-run,details,grid}-{light,dark}-{1440,960}.png`: the accents scenario (differences of a few hundred pixels per shot: the marks);
- `audit/zoom-a4-3-marks-dark.png`: 3× crops, before over after ("MÂU" → "MẪU" in the branch labels);
- `audit/{before,after}-a4-3-hc-{shell-run,settings-05}-{light,dark}-1440.png`: high contrast.

## Next (not in this package)

- High contrast and display scaling were emulated in Edge. A look at the real app under a Windows contrast theme and at 150 % needs the user's machine settings changed, so it waits for the user.

