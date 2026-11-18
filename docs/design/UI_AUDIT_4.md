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

## The audit

In progress.
